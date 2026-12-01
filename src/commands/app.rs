use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::core::install::{AnthropicSignature, Installer};
use crate::core::nest::Nest;
use crate::core::paths::Paths;
use crate::core::registry::{Record, RegistryStore};
use crate::core::release::OfficialReleases;
use crate::core::shell::{Shell, Terminal};
use crate::core::typing::{self, Typing};
use crate::ui::report;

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
        match registry.containing(&self.cwd) {
            Some((nest, _)) => Ok(nest),
            None => bail!(report::no_nest(&registry.below(&self.cwd), self.home())),
        }
    }

    pub fn record(&self, nest: &Nest) -> Result<Record> {
        let mut registry = self.store.load()?;
        registry
            .nests
            .remove(nest.root())
            .with_context(|| format!("{} is not in the list", nest.root().display()))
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
                .with_context(|| format!("{} is not in the list", nest.root().display()))?;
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

    pub fn terminal(&self) -> Option<Terminal> {
        let shell = Shell::parse(&std::env::var("SHELL").ok()?).ok()?;
        let zdotdir = std::env::var_os("ZDOTDIR").map(PathBuf::from);
        Some(Terminal::new(shell, self.home(), zdotdir.as_deref()))
    }

    /// From here on typing `claude` in the folder starts its own.
    /// `ENVAI_KEEP_SHELL=1` leaves the terminal's settings alone.
    pub fn make_typing_work(&self) -> Typing {
        let allowed = std::env::var_os("ENVAI_KEEP_SHELL").is_none();
        typing::set_up(self.terminal().as_ref(), allowed)
    }

    pub fn home(&self) -> &Path {
        &self.paths.home
    }
}
