//! On macOS the watch shows its notices through `terminal-notifier`, so a
//! notice is its own and a click opens `envai watch`, not Script Editor.
//! Where a person turns the watch on, it is installed with Homebrew when it
//! is missing; anywhere else, or without Homebrew, the notices go through
//! `osascript` as before.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::notify;
use crate::core::{bounded, programs};

/// An install that downloads one small program.
const LIMIT: Duration = Duration::from_secs(300);

/// What became of `terminal-notifier`.
#[derive(Debug, PartialEq, Eq)]
pub enum Got {
    /// Not macOS, or already installed: nothing to say.
    Had,
    Installed,
    /// No Homebrew to install it with.
    NoHomebrew,
    /// Homebrew tried and failed, with what it said last.
    Failed(String),
}

/// `terminal-notifier` there on this computer, installed by Homebrew's
/// `brew` on the person's PATH where it is not.
pub fn ensure_here() -> Got {
    let macos = cfg!(target_os = "macos");
    ensure(macos, std::env::var_os("PATH"), brew_install)
}

/// The same on `path`.
fn ensure(
    macos: bool,
    path: Option<OsString>,
    install: impl FnOnce(&Path) -> Result<(), String>,
) -> Got {
    if !macos || notify::notifier(true, path.clone()).is_some() {
        return Got::Had;
    }
    let Some(brew) = programs::find("brew", path, &[]) else {
        return Got::NoHomebrew;
    };
    match install(&brew) {
        Ok(()) => Got::Installed,
        Err(said) => Got::Failed(said),
    }
}

/// `brew install terminal-notifier`, its output kept, not shown.
fn brew_install(brew: &Path) -> Result<(), String> {
    let mut command = Command::new(brew);
    command
        .args(["install", "terminal-notifier"])
        .env("HOMEBREW_NO_ENV_HINTS", "1");
    let done =
        bounded::output(&mut command, LIMIT, 64 * 1024).map_err(|error| error.to_string())?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let last = said.lines().rev().find(|line| !line.trim().is_empty());
    Err(last.unwrap_or("brew failed").trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn program(dir: &Path, name: &str) {
        let file = dir.join(name);
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn it_is_installed_with_homebrew_on_macos_where_it_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = || Some(dir.path().as_os_str().to_owned());
        let never = |_: &Path| -> Result<(), String> { panic!("not asked") };
        assert_eq!(ensure(false, path(), never), Got::Had, "not macOS");
        program(dir.path(), "brew");
        let mut asked = None;
        let got = ensure(true, path(), |brew| {
            asked = Some(brew.to_path_buf());
            Ok(())
        });
        assert_eq!(got, Got::Installed);
        assert_eq!(asked, Some(dir.path().join("brew")), "the brew found");
        let failed = ensure(true, path(), |_| Err("no network".into()));
        assert_eq!(failed, Got::Failed("no network".into()));
        program(dir.path(), "terminal-notifier");
        assert_eq!(ensure(true, path(), never), Got::Had, "already there");
    }

    #[test]
    fn without_homebrew_it_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().as_os_str().to_owned());
        let got = ensure(true, path, |_| panic!("no brew to run"));
        assert_eq!(got, Got::NoHomebrew);
    }

    #[test]
    fn a_failed_install_says_what_brew_said_last() {
        let dir = tempfile::tempdir().unwrap();
        let brew = dir.path().join("brew");
        std::fs::write(
            &brew,
            "#!/bin/sh\necho \"$@\" >&2\necho 'Error: offline' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&brew, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(brew_install(&brew), Err("Error: offline".into()));
        std::fs::write(
            &brew,
            "#!/bin/sh\n[ \"$*\" = 'install terminal-notifier' ]\n",
        )
        .unwrap();
        assert_eq!(brew_install(&brew), Ok(()), "the formula named");
    }
}
