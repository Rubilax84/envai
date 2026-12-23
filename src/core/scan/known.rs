//! What the files read so far say of others: which of them are imported,
//! which are given to a shell, which are the parts and the manifests of
//! plugins, and by what names a file is found. A file is read as all of that
//! says; what is learned of it once it was read has it read so again, from
//! the bytes kept.

use super::follow;
use super::imports::Imports;
use super::manifest::{self, Manifests, Parts};
use super::names::Names;
use super::script::{Script, Scripts};
use super::ties::Said;
use super::walk::Taken;

#[derive(Debug, Default)]
pub struct Known {
    pub imports: Imports,
    pub manifests: Manifests,
    pub parts: Parts,
    pub names: Names,
    /// The files whose lines a shell runs, whatever their names.
    pub scripts: Scripts,
}

/// How a file is read, but for who imports it: that is told of a file read
/// before by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reads {
    pub part: manifest::Named,
    /// Of how many plugins it is the manifest.
    plugins: usize,
    /// A shell runs its lines so, and no name of it says that already.
    script: Option<Script>,
}

impl Known {
    /// What is `said` before anything is read.
    pub fn from(said: &Said) -> Self {
        let mut known = Self::default();
        for (path, script) in &said.scripts {
            known.scripts.note(path, *script);
        }
        said.imported.iter().for_each(|at| known.imports.mark(at));
        for (link, to) in &said.links {
            known.names.note(link.clone(), to);
        }
        known
    }

    pub fn of(&self, file: &Taken) -> Reads {
        let is_named = || file.names().any(follow::is_named_script);
        let script = self.scripts.of(&file.path);
        Reads {
            part: self.parts.of(file.names()),
            plugins: self.manifests.of(&file.path).len(),
            script: script.filter(|script| *script != Script::Shell || !is_named()),
        }
    }

    /// How much is known of parts, manifests and scripts: more, once more is
    /// said.
    pub fn count(&self) -> usize {
        self.parts.count() + self.manifests.count() + self.scripts.count()
    }
}
