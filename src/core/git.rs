//! Asking git about a folder without letting the folder answer back: a
//! repository's own settings may name programs, and git would run them.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

const GIT_DIR: &str = ".git";

/// What git says when the folder is in no repository after all.
const NO_REPOSITORY: &str = "not a git repository";

/// Whether a commit holds anything called `name` in the folder. macOS does not
/// tell `.ENVAI` from `.envai`, so neither does the question. Outside every
/// repository git is not asked at all: on a Mac without its developer tools
/// asking would bring up their installer. Inside one, a git that cannot
/// answer is an error, not a "no".
pub fn tracks(
    folder: &Path,
    name: &str,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<bool> {
    let in_repository = folder
        .ancestors()
        .any(|dir| dir.join(GIT_DIR).symlink_metadata().is_ok());
    if !in_repository {
        return Ok(false);
    }
    let output = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .arg("-C")
        .arg(folder)
        .args(["ls-files", "--"])
        .arg(format!(":(icase){name}"))
        .env_clear()
        .envs(env.into_iter().filter(|(name, _)| !is_gits(name)))
        .env("LC_ALL", "C")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .output()
        .context("git cannot be started to tell what is committed here")?;
    let said = String::from_utf8_lossy(&output.stderr);
    match output.status.success() {
        true => Ok(!output.stdout.is_empty()),
        false if said.contains(NO_REPOSITORY) => Ok(false),
        false => bail!(
            "git cannot tell what is committed here: {}",
            said.lines().next().unwrap_or("it says nothing")
        ),
    }
}

/// `GIT_DIR` and its kin would turn the question to another repository.
fn is_gits(name: &OsString) -> bool {
    name.as_encoded_bytes().starts_with(b"GIT_")
}
