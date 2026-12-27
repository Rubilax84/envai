//! What marketplaces say of the plugins a scan meets: each entry is read as
//! a manifest of the versions it is of, once, under a name of its own.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::marketplace::{Entry, Lists, Untold, Why};
use super::super::read::Raw;
use super::super::readme;
use super::super::trust::plugin_of;
use super::super::walk::Taken;

#[derive(Default)]
pub struct Entries {
    lists: Lists,
    /// The versions whose entries were looked for.
    met: HashSet<PathBuf>,
    read: HashMap<PathBuf, Raw>,
    /// The files that kept an entry from being told, each once.
    untold: BTreeMap<PathBuf, Why>,
}

/// An entry that gives an agent something, and the version it is of.
pub struct Given {
    pub entry: Entry,
    /// The real path of the version's folder.
    pub root: PathBuf,
    /// The profile that knows it is the one the version lies in, and no
    /// other with a link to it.
    pub is_own: bool,
}

impl Entries {
    /// The entries of the plugins `files` are in, by any of their names, of
    /// the versions not met before: what the profile a version is found in
    /// knows of it.
    pub fn of(&mut self, files: &[Taken]) -> Vec<Given> {
        let mut given = Vec::new();
        let roots = files.iter().flat_map(Taken::names).filter_map(plugin_of);
        for root in roots {
            // <profile>/plugins/cache/<marketplace>/<plugin>/<version>
            let plugins = root.ancestors().nth(4).map(Path::to_path_buf);
            if !self.met.insert(root.clone()) {
                continue;
            }
            let (Some(plugins), Ok(real)) = (plugins, root.canonicalize()) else {
                continue;
            };
            let is_own = root == real;
            for entry in self.lists.entries_of(&plugins, &root) {
                let entry = match entry {
                    Ok(entry) if readme::gives_nothing(&entry.value) => continue,
                    Ok(entry) => entry,
                    Err(Untold { file, why }) => {
                        self.untold.insert(file, why);
                        continue;
                    }
                };
                let text = || Raw::Entry(Arc::new(entry.text().into_bytes()));
                self.read.entry(entry.file.clone()).or_insert_with(text);
                let root = real.clone();
                given.push(Given {
                    entry,
                    root,
                    is_own,
                });
            }
        }
        given
    }

    /// The files met since that kept an entry from being told.
    pub fn untold(&mut self) -> impl Iterator<Item = Untold> + use<> {
        let untold = std::mem::take(&mut self.untold).into_iter();
        untold.map(|(file, why)| Untold { file, why })
    }

    /// The text of the entry told of as `path`.
    pub fn raw(&self, path: &Path) -> Option<Raw> {
        self.read.get(path).cloned()
    }
}
