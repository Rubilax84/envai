use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::fsutil::{private_dir, write_atomic};
use super::paths::Paths;

pub const NEST_DIR: &str = ".claude-nest";

/// The layout of one nested folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nest {
    root: PathBuf,
}

impl Nest {
    pub fn at(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn dir(&self) -> PathBuf {
        self.root.join(NEST_DIR)
    }

    pub fn binary(&self) -> PathBuf {
        self.dir().join("bin/claude")
    }

    /// The profile. macOS Keychain entries are keyed by this path, so the
    /// login belongs to this folder and to no other.
    pub fn profile(&self) -> PathBuf {
        self.dir().join("home")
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
            if dir.is_symlink() {
                bail!(
                    "{} is a symlink; claude-nest keeps the login in a real folder",
                    dir.display()
                )
            }
            private_dir(&dir)?;
        }
        write_atomic(&self.dir().join(".gitignore"), b"*\n")
    }

    /// A commit could otherwise replace the binary or the profile on a pull.
    pub fn refuse_if_tracked(&self) -> Result<()> {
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
        let name = self
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let trash = home.join(".Trash");
        let target = (1..)
            .map(|n| match n {
                1 => trash.join(format!("claude-nest {name}")),
                _ => trash.join(format!("claude-nest {name} {n}")),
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
        bail!("{} is inside another nest's own files", root.display())
    }
    Ok(root)
}
