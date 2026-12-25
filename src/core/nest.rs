use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::fsutil::{private_dir, write_atomic};
use super::git;
use super::paths::Paths;
use super::trash::Trash;

pub const NEST_DIR: &str = ".envai";

/// Where the Claude of a folder keeps its login and everything else.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Keep {
    /// Inside the folder: nothing else can use it.
    Folder,
    /// A profile with a name, which several folders use.
    Profile { home: PathBuf, dir: PathBuf },
}

/// One folder and the Claude that works in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nest {
    root: PathBuf,
    keep: Keep,
    /// The project the folder is a copy of, which the walls keep shut.
    original: Option<PathBuf>,
}

impl Nest {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            keep: Keep::Folder,
            original: None,
        }
    }

    /// The folder on a profile it shares with others.
    pub fn on_profile(root: &Path, home: &Path, paths: &Paths) -> Self {
        Self {
            root: root.to_path_buf(),
            keep: Keep::Profile {
                home: home.to_path_buf(),
                dir: paths.profile_dir(home),
            },
            original: None,
        }
    }

    /// The same, where the folder is a copy of `project`. Only envai says so,
    /// in its own memory: no argument or setting does, so none can unsay it.
    pub fn copy_of(self, project: &Path) -> Self {
        Self {
            original: Some(project.to_path_buf()),
            ..self
        }
    }

    pub fn original(&self) -> Option<&Path> {
        self.original.as_deref()
    }

    pub fn is_shared(&self) -> bool {
        matches!(self.keep, Keep::Profile { .. })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn dir(&self) -> PathBuf {
        match &self.keep {
            Keep::Folder => self.root.join(NEST_DIR),
            Keep::Profile { dir, .. } => dir.clone(),
        }
    }

    pub fn binary(&self) -> PathBuf {
        self.dir().join("bin/claude")
    }

    /// The profile. macOS Keychain entries are keyed by this path, so one
    /// inside the folder belongs to this folder and to no other.
    pub fn profile(&self) -> PathBuf {
        match &self.keep {
            Keep::Folder => self.dir().join("home"),
            Keep::Profile { home, .. } => home.clone(),
        }
    }

    pub fn settings_dir(&self) -> PathBuf {
        self.dir().join("settings")
    }

    /// What the folder's Claude is started from, and never changes itself.
    pub fn guarded(&self) -> [PathBuf; 2] {
        [self.dir().join("bin"), self.settings_dir()]
    }

    pub fn create(&self) -> Result<()> {
        for dir in [
            self.dir(),
            self.dir().join("bin"),
            self.profile(),
            self.settings_dir(),
        ] {
            if dir.is_symlink() && !self.is_shared() {
                bail!(
                    "{} is a symlink; envai keeps the login in a real folder",
                    dir.display()
                )
            }
            private_dir(&dir)?;
        }
        write_atomic(&self.dir().join(".gitignore"), b"*\n")
    }

    /// A commit could otherwise replace the binary or the profile on a pull.
    pub fn refuse_if_tracked(&self) -> Result<()> {
        if self.is_shared() {
            return Ok(());
        }
        if git::tracks(&self.root, NEST_DIR, std::env::vars_os())? {
            bail!(
                "git tracks files in {NEST_DIR}, so a commit could replace this Claude or its \
                 profile. Run: git rm -r --cached ':(icase){NEST_DIR}'"
            )
        }
        Ok(())
    }

    /// Puts the profile into the Trash, where it can be found again.
    pub fn move_to_trash(&self, trash: &Trash) -> Result<Option<PathBuf>> {
        let target = match self.profile().starts_with(self.dir()) {
            true => self.dir(),
            false => self.profile(),
        };
        if !target.exists() && !target.is_symlink() {
            if target != self.dir() && self.dir().exists() {
                std::fs::remove_dir_all(self.dir())?;
            }
            return Ok(None);
        }
        let named_after = match self.is_shared() {
            true => target.clone(),
            false => self.root.clone(),
        };
        let name = named_after
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let trashed = trash.put(&target, &format!("envai {name}"))?;
        if target != self.dir() && self.dir().exists() {
            std::fs::remove_dir_all(self.dir())?;
        }
        Ok(Some(trashed))
    }
}

/// The real path of a folder that may hold a nest, or why it may not.
pub fn checked_root(folder: &Path, paths: &Paths) -> Result<PathBuf> {
    let root = folder
        .canonicalize()
        .with_context(|| format!("there is no folder {}", folder.display()))?;
    if !root.is_dir() {
        bail!("{} is not a folder", root.display())
    }
    if paths.home.starts_with(&root) {
        bail!(
            "{} holds your whole home folder; choose a project folder",
            root.display()
        )
    }
    if root.components().any(|part| part.as_os_str() == NEST_DIR) {
        bail!("{} is inside another folder's .envai", root.display())
    }
    Ok(root)
}
