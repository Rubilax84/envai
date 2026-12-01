use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::config::NestConfig;
use super::fsutil::{private_dir, write_atomic};
use super::install::Installed;
use super::nest::Nest;

/// One folder as the registry remembers it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub config: NestConfig,
    #[serde(default)]
    pub installed: Option<Installed>,
}

/// Every folder this user nested. It lives outside the folders on purpose:
/// a repository that ships its own `.claude-nest` is not in here, so nothing
/// of it ever runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    #[serde(default)]
    pub nests: BTreeMap<PathBuf, Record>,
}

impl Registry {
    /// The innermost nest that holds `dir`.
    pub fn containing(&self, dir: &Path) -> Option<(Nest, &Record)> {
        dir.ancestors()
            .find_map(|root| self.nests.get(root).map(|record| (Nest::at(root), record)))
    }

    /// The nests under `dir`, the nearest first. One whose folder was deleted
    /// is of no help to somebody looking for a place to go.
    pub fn below(&self, dir: &Path) -> Vec<&Path> {
        let mut roots: Vec<&Path> = self
            .nests
            .keys()
            .map(PathBuf::as_path)
            .filter(|root| *root != dir && root.starts_with(dir) && root.is_dir())
            .collect();
        roots.sort_by_key(|root| root.components().count());
        roots
    }
}

pub struct RegistryStore {
    file: PathBuf,
}

impl RegistryStore {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }

    pub fn load(&self) -> Result<Registry> {
        match fs::read(&self.file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .with_context(|| format!("{} is not readable as a registry", self.file.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
            Err(error) => {
                Err(error).with_context(|| format!("cannot read {}", self.file.display()))
            }
        }
    }

    /// Reads, changes and writes under a lock: two terminals may be nesting
    /// two folders at once.
    pub fn update<T>(&self, change: impl FnOnce(&mut Registry) -> Result<T>) -> Result<T> {
        let dir = self.file.parent().context("the registry has no folder")?;
        private_dir(dir)?;
        let _lock = self.lock(dir)?;
        let mut registry = self.load()?;
        let result = change(&mut registry)?;
        write_atomic(&self.file, &serde_json::to_vec_pretty(&registry)?)?;
        Ok(result)
    }

    fn lock(&self, dir: &Path) -> Result<File> {
        let path = dir.join("nests.lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("cannot open {}", path.display()))?;
        file.lock()
            .with_context(|| format!("cannot lock {}", path.display()))?;
        Ok(file)
    }
}
