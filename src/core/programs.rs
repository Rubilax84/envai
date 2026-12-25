//! Programs envai starts but does not bring itself, such as the agents a
//! person types and codeglance: where one is found, and how a person gets one
//! that is not.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::fsutil::when_not_busy;

/// How a program is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Getting {
    /// The command that installs it, the installer first.
    pub command: &'static [&'static str],
    /// The program given what the command prints, as an install script is
    /// given to a shell. The two are joined by a pipe, never by a shell.
    pub piped_to: Option<&'static str>,
    /// Where the installer comes from where it is not here either.
    pub installer_from: &'static str,
    /// Where under the home folder it puts the program, where that is not
    /// on `PATH` until a terminal reads its profile again.
    pub lands_in: Option<&'static str>,
}

/// Node's package manager, which installs the agents.
pub const NODE: &str = "https://nodejs.org";

impl Getting {
    /// The command as a person would type it.
    pub fn line(&self) -> String {
        let command = self.command.join(" ");
        match self.piped_to {
            Some(shell) => format!("{command} | {shell}"),
            None => command,
        }
    }

    /// The package npm installs it from, where npm is its installer: its
    /// newest version is published there.
    pub fn npm_package(&self) -> Option<&'static str> {
        match self.command {
            ["npm", "install", "-g", package] => Some(package),
            _ => None,
        }
    }

    /// Where else than on `PATH` the installer and what it installs are.
    pub fn also(&self, home: &Path) -> Vec<PathBuf> {
        self.lands_in.iter().map(|dir| home.join(dir)).collect()
    }

    /// Installs it, the installer showing its progress at the terminal. The
    /// installer is looked for on `path` (the `PATH` variable), then where
    /// it installs under `home`.
    pub fn run(&self, path: Option<OsString>, home: &Path) -> Result<()> {
        let also = self.also(home);
        let installer = self.command[0];
        let found = |name: &str| {
            find(name, path.clone(), &also).with_context(|| {
                format!(
                    "{name} is not here: get it from {}, then run: {}",
                    self.installer_from,
                    self.line()
                )
            })
        };
        let mut command = Command::new(found(installer)?);
        command.args(&self.command[1..]);
        let what = self.command.last().copied().unwrap_or_default();
        let Some(shell) = self.piped_to else {
            if !started(&mut command, installer)?.success() {
                bail!("{installer} did not install {what}")
            }
            return Ok(());
        };
        let shell_program = found(shell)?;
        // The whole script first: a fetch cut off halfway would otherwise
        // have the shell run the half that came.
        command.stderr(Stdio::inherit());
        let fetched = when_not_busy(|| command.output())
            .with_context(|| format!("cannot start {installer}"))?;
        if !fetched.status.success() || fetched.stdout.is_empty() {
            bail!("{installer} could not fetch {what}")
        }
        let mut shell_command = Command::new(shell_program);
        shell_command.stdin(Stdio::piped());
        let mut running = when_not_busy(|| shell_command.spawn())
            .with_context(|| format!("cannot start {shell}"))?;
        if let Some(mut stdin) = running.stdin.take() {
            // A shell that ends before reading it all says so by its status.
            let _ = stdin.write_all(&fetched.stdout);
        }
        let ran = running
            .wait()
            .with_context(|| format!("cannot start {shell}"))?;
        if !ran.success() {
            bail!("the installer from {what} did not finish")
        }
        Ok(())
    }
}

/// The status `command`, named `name`, ends with. A program written a moment
/// ago may still be held open for writing by another thread's fork.
pub fn started(command: &mut Command, name: &str) -> Result<std::process::ExitStatus> {
    when_not_busy(|| command.status()).with_context(|| format!("cannot start {name}"))
}

/// The program `name` on `path`, or in one of `also`: the first file there
/// that may be run. A folder of `path` that is not a whole path (`.`, an
/// empty entry, `bin`) is wherever envai happens to be, and is passed over.
pub fn find(name: &str, path: Option<OsString>, also: &[PathBuf]) -> Option<PathBuf> {
    candidates(name, path, also).next()
}

/// Where a system looks for a program when nobody says where.
const UNSAID: &str = "/usr/bin:/bin";
/// A folder there is on no system.
const NOWHERE: &str = "/nonexistent";

/// What [`find`] finds, to start: the system, given the bare name, would
/// look in the entries passed over there too. Where it finds nothing, a path
/// at which nothing is, so that it cannot be started and the caller says so
/// in its own words.
pub fn to_start(name: &str, path: Option<OsString>, also: &[PathBuf]) -> PathBuf {
    let path = path.unwrap_or_else(|| UNSAID.into());
    find(name, Some(path), also).unwrap_or_else(|| Path::new(NOWHERE).join(name))
}

/// The same on the terminal's own `PATH` alone.
pub fn here(name: &str) -> PathBuf {
    to_start(name, std::env::var_os("PATH"), &[])
}

/// Every copy of `name` there, in the order [`find`] looks: a link and the
/// file it leads to, or one folder named twice, count once.
pub fn find_all(name: &str, path: Option<OsString>, also: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = Vec::new();
    let mut copies = Vec::new();
    for file in candidates(name, path, also) {
        let real = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !seen.contains(&real) {
            seen.push(real);
            copies.push(file);
        }
    }
    copies
}

fn candidates(
    name: &str,
    path: Option<OsString>,
    also: &[PathBuf],
) -> impl Iterator<Item = PathBuf> {
    let dirs: Vec<PathBuf> =
        path.map_or_else(Vec::new, |path| std::env::split_paths(&path).collect());
    dirs.into_iter()
        .filter(|dir| dir.is_absolute())
        .chain(also.iter().cloned())
        .map(move |dir| dir.join(name))
        .filter(|file| is_program(file))
}

fn is_program(file: &Path) -> bool {
    file.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}
