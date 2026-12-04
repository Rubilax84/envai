//! Programs envai starts but does not bring itself, such as the agents a
//! person types and codeglance: where one is found, and how a person gets one
//! that is not.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// How a program is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Getting {
    /// The command that installs it, the installer first.
    pub command: &'static [&'static str],
    /// Where the installer comes from where it is not here either.
    pub installer_from: &'static str,
}

/// Node's package manager, which installs the agents.
pub const NODE: &str = "https://nodejs.org";

impl Getting {
    /// The command as a person would type it.
    pub fn line(&self) -> String {
        self.command.join(" ")
    }

    /// Installs it, the installer showing its progress at the terminal. The
    /// installer is looked for on `path` (the `PATH` variable), then in `also`.
    pub fn run(&self, path: Option<OsString>, also: &[PathBuf]) -> Result<()> {
        let installer = self.command[0];
        let found = find(installer, path, also).with_context(|| {
            format!(
                "{installer} is not here: get it from {}, then run: {}",
                self.installer_from,
                self.line()
            )
        })?;
        let status = Command::new(found)
            .args(&self.command[1..])
            .status()
            .with_context(|| format!("cannot start {installer}"))?;
        if !status.success() {
            let what = self.command.last().copied().unwrap_or_default();
            bail!("{installer} did not install {what}")
        }
        Ok(())
    }
}

/// The program `name` on `path`, or in one of `also`: the first file there
/// that may be run.
pub fn find(name: &str, path: Option<OsString>, also: &[PathBuf]) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> =
        path.map_or_else(Vec::new, |path| std::env::split_paths(&path).collect());
    dirs.into_iter()
        .chain(also.iter().cloned())
        .map(|dir| dir.join(name))
        .find(|file| is_program(file))
}

fn is_program(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
