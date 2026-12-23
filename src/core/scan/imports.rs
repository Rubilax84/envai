//! Which files the agent reads in whole because another names them with
//! `@path`. A file is often read before anything is found to import it: in
//! a folder read all the way down, or beside the file that imports it. What
//! such a file would import is kept by name as it is read, so once it is
//! imported those files are followed without reading it again. A file is
//! marked once, so files that import each other in a ring end there.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::follow::Followed;
use super::named::Bases;
use super::names::Folders;

#[derive(Debug, Default)]
pub struct Imports {
    /// The files imported.
    importing: HashSet<PathBuf>,
    /// What the files read as not imported would import.
    kept: HashMap<PathBuf, Mentions>,
    /// Those of them found to be imported since the last step.
    late: Vec<(PathBuf, Mentions)>,
}

/// What a file names to import, and the SHA-256 it was read under.
#[derive(Debug, PartialEq, Eq)]
pub struct Mentions {
    pub names: Vec<String>,
    pub sha256: Option<String>,
}

/// A file read before it was found to be imported, and what it imports.
#[derive(Debug)]
pub struct Late {
    pub path: PathBuf,
    pub sha256: Option<String>,
    pub followed: Followed,
}

impl Imports {
    pub fn is_importing(&self, path: &Path) -> bool {
        self.importing.contains(path)
    }

    /// Keeps what `path`, read as not imported, would import; nothing where
    /// it was read as imported.
    pub fn keep(&mut self, path: PathBuf, mentions: Mentions) {
        match mentions.names.is_empty() {
            true => drop(self.kept.remove(&path)),
            false => drop(self.kept.insert(path, mentions)),
        }
    }

    /// Marks `path` as imported; what was kept of it is given out once.
    pub fn mark(&mut self, path: &Path) {
        self.importing.insert(path.to_path_buf());
        if let Some(kept) = self.kept.remove_entry(path) {
            self.late.push(kept);
        }
    }

    pub fn any_late(&self) -> bool {
        !self.late.is_empty()
    }

    /// The files found to be imported after they were read, each once; and
    /// what each imports from its `folders`.
    pub fn late(&mut self, bases: &Bases, folders: impl Fn(&Path) -> Folders) -> Vec<Late> {
        let late = std::mem::take(&mut self.late).into_iter();
        let late = late.map(|(path, Mentions { names, sha256 })| {
            let mut followed = Followed::default();
            for from in folders(&path).iter() {
                followed.import(from.name, &names, bases);
            }
            Late {
                path,
                sha256,
                followed,
            }
        });
        late.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mentions(names: &[&str]) -> Mentions {
        Mentions {
            names: names.iter().map(|&name| name.to_owned()).collect(),
            sha256: Some("sha".into()),
        }
    }

    #[test]
    fn a_file_read_anew_as_an_importing_one_has_nothing_left_to_import() {
        let page = PathBuf::from("/r/page.md");
        let mut imports = Imports::default();
        imports.keep(page.clone(), mentions(&["next.md"]));
        imports.keep(page.clone(), mentions(&[]));
        imports.mark(&page);
        assert!(!imports.any_late());
    }

    #[test]
    fn a_file_read_before_it_is_imported_is_told_of_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (page, next) = (root.join("page.md"), root.join("next.md"));
        std::fs::write(&next, "x").unwrap();
        let bases = Bases {
            project: Some(root.clone()),
            ..Bases::default()
        };
        let mut imports = Imports::default();
        imports.keep(page.clone(), mentions(&["next.md", "gone.md"]));
        imports.keep(next.clone(), mentions(&[]));
        assert!(!imports.any_late() && !imports.is_importing(&page));
        imports.mark(&page);
        imports.mark(&page);
        imports.mark(&next);
        assert!(imports.any_late() && imports.is_importing(&page));
        let late = imports.late(&bases, Folders::alone);
        assert_eq!(late.len(), 1, "one with nothing to import is no news");
        assert_eq!((&late[0].path, late[0].followed.leads.len()), (&page, 1));
        assert_eq!(late[0].followed.leads[0].path, next);
        assert_eq!(late[0].sha256.as_deref(), Some("sha"));
        imports.mark(&page);
        assert!(!imports.any_late(), "a ring ends here");
    }
}
