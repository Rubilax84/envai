//! Asking git about a folder without letting the folder answer back: a
//! repository's own settings may name programs, and git would run them.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

/// Whether a commit holds anything called `name` in the folder. macOS does not
/// tell `.ENVAI` from `.envai`, so neither does the question. Where there is
/// no git, or no repository, there is no commit either.
pub fn tracks(
    folder: &Path,
    name: &str,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> bool {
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
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    output.is_ok_and(|output| output.status.success() && !output.stdout.is_empty())
}

/// `GIT_DIR` and its kin would turn the question to another repository.
fn is_gits(name: &OsString) -> bool {
    name.as_encoded_bytes().starts_with(b"GIT_")
}
