use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Where claude-nest keeps what does not belong to one folder.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl Paths {
    /// `CLAUDE_NEST_DIR` moves both directories, for tests and for trying
    /// the tool without touching the real registry.
    pub fn from_env() -> Result<Self> {
        let home = std::env::var_os("HOME").context("HOME is not set")?;
        let home = PathBuf::from(home);
        let home = home.canonicalize().unwrap_or(home);
        let moved = std::env::var_os("CLAUDE_NEST_DIR").map(PathBuf::from);
        Ok(Self::new(&home, moved.as_deref()))
    }

    pub fn new(home: &Path, moved: Option<&Path>) -> Self {
        let (config_dir, cache_dir) = match moved {
            Some(dir) => (dir.join("config"), dir.join("cache")),
            None => (
                home.join(".config/claude-nest"),
                home.join("Library/Caches/claude-nest"),
            ),
        };
        Self {
            home: home.to_path_buf(),
            config_dir,
            cache_dir,
        }
    }

    pub fn registry_file(&self) -> PathBuf {
        self.config_dir.join("nests.json")
    }

    /// Where the official installer leaves its binaries: a copy already on
    /// the disk saves a 400 MB download.
    pub fn official_versions(&self) -> PathBuf {
        self.home.join(".local/share/claude/versions")
    }
}
