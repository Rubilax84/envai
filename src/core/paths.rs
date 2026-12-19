use std::path::{Path, PathBuf};

use super::os::{Os, Places};
use super::release::Version;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

/// Where envai keeps what does not belong to one folder.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    /// Where the working copies of projects are. Not in `config_dir`: an
    /// agent works in one, and that folder is shut to every confined agent.
    pub copies_dir: PathBuf,
    /// Where the system keeps what is not envai's own.
    pub places: Places,
    /// Where `ENVAI_DIR` moved the list of profiles; none for the person's
    /// usual list.
    pub moved: Option<PathBuf>,
}

impl Paths {
    /// `ENVAI_DIR` moves every folder of envai's own, for tests and for
    /// trying the tool without touching the real list. The home folder stays
    /// the person's: what there is one of on a computer (the gh wrapper, the
    /// watch) belongs to the list it was made for, see `is_list_in`.
    pub fn from_env() -> Result<Self> {
        let home = std::env::var_os("HOME").context("HOME is not set")?;
        let home = PathBuf::from(home);
        let home = home.canonicalize().unwrap_or(home);
        let moved = std::env::var_os("ENVAI_DIR").map(PathBuf::from);
        let places = Places::of(Os::here(), &home, |name| std::env::var_os(name));
        Ok(Self::with(&home, moved.as_deref(), places))
    }

    /// This system's places as they are without a word from the environment.
    pub fn new(home: &Path, moved: Option<&Path>) -> Self {
        Self::with(home, moved, Places::of(Os::here(), home, |_| None))
    }

    pub fn with(home: &Path, moved: Option<&Path>, places: Places) -> Self {
        let (config_dir, cache_dir, copies_dir) = match moved {
            Some(dir) => (dir.join("config"), dir.join("cache"), dir.join("copies")),
            None => (
                home.join(".config/envai"),
                places.caches.join("envai"),
                home.join(".local/share/envai/copies"),
            ),
        };
        Self {
            home: home.to_path_buf(),
            config_dir,
            cache_dir,
            copies_dir,
            places,
            moved: moved.map(Path::to_path_buf),
        }
    }

    /// Whether this is the list `moved` names, as `ENVAI_DIR` does: what was
    /// made for another is left as it is.
    pub fn is_list_in(&self, moved: Option<&Path>) -> bool {
        self.moved.as_deref().map(real) == moved.map(real)
    }

    /// The moved list's folder by its real path; none for the usual list.
    pub fn moved_list(&self) -> Option<PathBuf> {
        self.moved.as_deref().map(real)
    }

    pub fn registry_file(&self) -> PathBuf {
        self.config_dir.join("nests.json")
    }

    /// Where the rooms agents discuss in are kept.
    pub fn rooms_dir(&self) -> PathBuf {
        self.config_dir.join("rooms")
    }

    /// What envai remembers of each working copy, out of its agent's reach.
    pub fn copies_kept_dir(&self) -> PathBuf {
        self.config_dir.join("copies")
    }

    pub fn recall_cache_dir(&self) -> PathBuf {
        self.cache_dir.join("recall")
    }

    pub fn models_dir(&self) -> PathBuf {
        self.cache_dir.join("models")
    }

    /// Where a new named profile goes.
    pub fn profiles_dir(&self) -> PathBuf {
        self.config_dir.join("profiles")
    }

    /// What envai keeps for a profile: beside it for one it made, away from
    /// it for one that was there before.
    pub fn profile_dir(&self, home: &Path) -> PathBuf {
        match home.parent() {
            Some(dir) if dir.starts_with(self.profiles_dir()) => dir.to_path_buf(),
            _ => self.profiles_dir().join(path_hash(home)),
        }
    }

    /// Where the official installer leaves its binaries: a copy already on
    /// the disk saves a 400 MB download.
    pub fn official_versions(&self) -> PathBuf {
        self.home.join(".local/share/claude/versions")
    }

    /// The version `claude` is without envai: the official installer links it.
    pub fn usual_version(&self) -> Option<Version> {
        let target = std::fs::read_link(self.home.join(".local/bin/claude")).ok()?;
        target.file_name()?.to_str()?.parse().ok()
    }
}

/// One folder by one name, however it was written, where it is there.
fn real(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

fn path_hash(path: &Path) -> String {
    hex::encode(&Sha256::digest(path.as_os_str().as_encoded_bytes())[..6])
}
