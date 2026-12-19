//! What Claude Code's own sandbox needs of the system before a session whose
//! commands are held in it may start. macOS has its sandbox built in; on Linux the walls are
//! bubblewrap's, and socat carries the network through them. A confined
//! session where they could not stand is refused, never started without
//! them.

use std::ffi::OsString;

use anyhow::{Result, bail};

use super::os::Os;
use super::programs;

/// The programs Claude's sandbox starts on Linux.
pub const LINUX_NEEDS: [&str; 2] = ["bwrap", "socat"];
/// How the common systems install both.
const INSTALL: &str = "apt install bubblewrap socat, or dnf install bubblewrap socat";

/// Those the sandbox needs on `os` that `path`, the `PATH` variable Claude
/// is started with, does not lead to.
pub fn missing(os: Os, path: Option<OsString>) -> Vec<&'static str> {
    match os {
        Os::Mac => Vec::new(),
        Os::Linux => LINUX_NEEDS
            .into_iter()
            .filter(|program| programs::find(program, path.clone(), &[]).is_none())
            .collect(),
    }
}

/// What is missing and how to get it, for the refusal and for the doctor.
pub fn advice(missing: &[&str]) -> String {
    let (are, them) = match missing.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    format!(
        "{} {are} not installed; install {them} with {INSTALL}",
        missing.join(" and ")
    )
}

/// Nothing starts with its commands held unless the sandbox can be built.
pub fn refuse_if_missing(os: Os, path: Option<OsString>) -> Result<()> {
    let missing = missing(os, path);
    if missing.is_empty() {
        return Ok(());
    }
    bail!(
        "the commands here run in Claude's sandbox, and it cannot be built: {}. \
         Nothing was started",
        advice(&missing)
    )
}
