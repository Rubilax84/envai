//! Where codeglance is installed and how: found on `PATH` or where cargo
//! puts it, installed with Homebrew where `brew` is, brought up to date and
//! taken away by whatever put it there.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::NAME;
use crate::core::programs::{self, Getting};

/// Its formula in envai's Homebrew tap: a ready binary for the Mac.
const FORMULA: &str = "rubilax84/tap/codeglance";
/// How it is installed where Homebrew is: the ready binary, in seconds.
const HOMEBREW: Getting = Getting {
    command: &["brew", "install", FORMULA],
    piped_to: None,
    installer_from: "https://brew.sh",
    lands_in: None,
};
/// How Homebrew brings the one it installed up to date.
const HOMEBREW_UPGRADE: Getting = Getting {
    command: &["brew", "upgrade", FORMULA],
    ..HOMEBREW
};
/// How it is installed elsewhere: from crates.io, built here.
pub const CARGO: Getting = Getting {
    command: &["cargo", "install", "--locked", NAME],
    piped_to: None,
    installer_from: "https://rustup.rs",
    lands_in: Some(".cargo/bin"),
};
/// The folder Homebrew keeps what it installed in, under its prefix.
const CELLAR: &str = "Cellar";
/// The program on `path` (the `PATH` variable), or where cargo installs it.
pub fn program(path: Option<OsString>, home: &Path) -> Option<PathBuf> {
    programs::find(NAME, path, &CARGO.also(home))
}

/// Every copy on `path` and where cargo installs it, the one [`program`]
/// finds first.
pub fn copies(path: Option<OsString>, home: &Path) -> Vec<PathBuf> {
    programs::find_all(NAME, path, &CARGO.also(home))
}

/// How it is installed here: with Homebrew where `brew` is on `path`, which
/// needs no Rust; else built by cargo.
pub fn getting(path: Option<OsString>) -> Getting {
    match programs::find("brew", path, &[]) {
        Some(_) => HOMEBREW,
        None => CARGO,
    }
}

/// How the newest takes the place of `program`: the way that one was
/// installed; with none, the way [`getting`] installs it.
pub fn upgrading(program: Option<&Path>, path: Option<OsString>) -> Getting {
    program.map_or_else(|| getting(path), as_installed)
}

/// Homebrew's is a link into its cellar, and `brew install` leaves an
/// installed one as it is; anything else cargo builds again.
fn as_installed(program: &Path) -> Getting {
    match by_homebrew(program) {
        true => HOMEBREW_UPGRADE,
        false => CARGO,
    }
}

/// What takes `copy` away: the installer that put it there, else the file.
pub fn removing(copy: &Path, home: &Path) -> String {
    if by_homebrew(copy) {
        return format!("brew uninstall {FORMULA}");
    }
    match CARGO
        .also(home)
        .iter()
        .any(|dir| copy.parent() == Some(dir.as_path()))
    {
        true => format!("cargo uninstall {NAME}"),
        false => format!("rm {}", copy.display()),
    }
}

/// Homebrew's copy is a link into its cellar.
fn by_homebrew(program: &Path) -> bool {
    let real = fs::canonicalize(program).unwrap_or_default();
    real.components().any(|part| part.as_os_str() == CELLAR)
}

/// Installs it the way [`getting`] says, at the terminal.
pub fn install(path: Option<OsString>, home: &Path) -> Result<()> {
    getting(path.clone()).run(path, home)
}
