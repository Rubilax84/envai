use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::core::install::{AnthropicSignature, Installer};
use crate::core::nest::Nest;
use crate::core::paths::Paths;
use crate::core::registry::{Record, RegistryStore};
use crate::core::release::OfficialReleases;
use crate::core::shell::Shell;

/// What every command works with, wired in one place.
pub struct App {
    pub paths: Paths,
    pub store: RegistryStore,
    pub cwd: PathBuf,
    releases: OfficialReleases,
}

impl App {
    pub fn new() -> Result<Self> {
        let paths = Paths::from_env()?;
        let cwd = std::env::current_dir().context("the folder you are in is gone")?;
        Ok(Self {
            store: RegistryStore::new(paths.registry_file()),
            cwd: cwd.canonicalize()?,
            releases: OfficialReleases::default(),
            paths,
        })
    }

    /// The nest the person stands in.
    pub fn here(&self) -> Result<Nest> {
        let registry = self.store.load()?;
        let found = registry.containing(&self.cwd).map(|(nest, _)| nest);
        found.context("this folder has no nest. Run claude-nest init to install Claude into it")
    }

    pub fn record(&self, nest: &Nest) -> Result<Record> {
        let mut registry = self.store.load()?;
        registry
            .nests
            .remove(nest.root())
            .with_context(|| format!("{} has no nest", nest.root().display()))
    }

    pub fn change(
        &self,
        nest: &Nest,
        change: impl FnOnce(&mut Record) -> Result<()>,
    ) -> Result<()> {
        self.store.update(|registry| {
            let record = registry
                .nests
                .get_mut(nest.root())
                .with_context(|| format!("{} has no nest", nest.root().display()))?;
            change(record)
        })
    }

    pub fn installer(&self) -> Installer<'_> {
        Installer {
            releases: &self.releases,
            signature: &AnthropicSignature,
            cache_dir: self.paths.cache_dir.clone(),
            official_versions: self.paths.official_versions(),
        }
    }

    pub fn shell(&self) -> Option<Shell> {
        std::env::var("SHELL")
            .ok()
            .and_then(|raw| Shell::parse(&raw).ok())
    }

    pub fn home(&self) -> &Path {
        &self.paths.home
    }
}
