//! How the system starts `envai watch --run` by itself: when a place the
//! agents read changes, every hour, and once when it is loaded. Each system
//! has its own way (`Launchd`, `Systemd`); this is all the rest needs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Result, bail};

use super::launchd::Launchd;
use super::systemd::Systemd;
use crate::core::bounded;
use crate::core::programs;

/// What the system knows the watch by.
pub const LABEL: &str = "dev.envai.watch";
/// What it runs, after envai itself.
pub const RUN: [&str; 2] = ["watch", "--run"];
/// How often it runs when nothing changed.
pub const HOURLY: u64 = 3600;
/// How long a system command may take.
const LIMIT: Duration = Duration::from_secs(30);

/// What the watch is set up with.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// envai, by its real path.
    pub binary: PathBuf,
    /// The places that start a run when they change; each one there.
    pub paths: Vec<PathBuf>,
    /// The environment it runs with: names and values.
    pub env: Vec<(String, String)>,
}

pub trait Service {
    /// Written and started; written again over one there.
    fn install(&self, plan: &Plan) -> Result<()>;
    /// Stopped and gone; nothing there is no error.
    fn remove(&self) -> Result<()>;
    /// The file whose change says it was changed by someone else.
    fn unit_file(&self) -> PathBuf;
    /// The envai it starts, as written; none where it is not there.
    fn installed_binary(&self) -> Option<PathBuf>;
    /// What the variable `name` is in its environment, as written; none
    /// where it is not set there.
    fn installed_env(&self, name: &str) -> Option<String>;
}

/// This system's, with `tool` its command (`launchctl` or `systemctl`)
/// where it is not found as usual.
pub fn here(home: &Path, tool: Option<OsString>) -> Box<dyn Service> {
    if cfg!(target_os = "macos") {
        let tool = tool.unwrap_or_else(|| programs::here("launchctl").into());
        Box::new(Launchd::new(home, tool))
    } else {
        let tool = tool.unwrap_or_else(|| programs::here("systemctl").into());
        Box::new(Systemd::new(home, tool))
    }
}

/// `text` where no line can be broken in it: a path that holds a control
/// character is refused, not written.
pub fn plain(text: &str) -> Result<&str> {
    match text.chars().any(char::is_control) {
        true => bail!("{text:?} holds a character that cannot be written"),
        false => Ok(text),
    }
}

/// `tool` run with `args`; why it failed, where it did.
pub fn ran(tool: &OsString, args: &[&str]) -> Result<()> {
    let mut command = Command::new(tool);
    command.args(args);
    let printed = bounded::output(&mut command, LIMIT, 64 * 1024)?;
    if !printed.status.success() {
        let said = String::from_utf8_lossy(&printed.stderr);
        let last = said.lines().rev().find(|line| !line.trim().is_empty());
        let name = Path::new(tool).file_name().unwrap_or(tool);
        bail!(
            "{} {} failed: {}",
            name.display(),
            args.join(" "),
            last.unwrap_or("no reason given")
        )
    }
    Ok(())
}
