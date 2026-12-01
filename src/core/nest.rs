use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::fsutil::{private_dir, write_atomic};
use super::paths::Paths;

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
}

impl Nest {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            keep: Keep::Folder,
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
        }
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
        let Ok(output) = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["ls-files", "--", NEST_DIR])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return Ok(());
        };
        if output.status.success() && !output.stdout.is_empty() {
            bail!(
                "git tracks files in {NEST_DIR}, so a commit could replace this Claude or its \
                 profile. Run: git rm -r --cached {NEST_DIR}"
            )
        }
        Ok(())
    }

    /// Puts the folder's Claude into the Trash, where it can be found again.
    pub fn move_to_trash(&self, home: &Path) -> Result<Option<PathBuf>> {
        if !self.dir().exists() {
            return Ok(None);
        }
        let named_after = match self.is_shared() {
            true => self.dir(),
            false => self.root.clone(),
        };
        let name = named_after
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let trash = home.join(".Trash");
        let target = (1..)
            .map(|n| match n {
                1 => trash.join(format!("envai {name}")),
                _ => trash.join(format!("envai {name} {n}")),
            })
            .find(|path| !path.exists())
            .expect("an unused name exists");
        fs::rename(self.dir(), &target)
            .with_context(|| format!("cannot move {} to the Trash", self.dir().display()))?;
        Ok(Some(target))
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
