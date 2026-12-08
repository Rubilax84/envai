//! How `--tune` runs Python: isolated (`-I`: no user site, no PYTHON*
//! variables, not the current folder on the path), with an environment of
//! envai's choosing instead of the caller's, every cache inside the tune
//! folder, and at the utility QoS and a lower priority, so the Mac stays
//! responsive through a half-hour GPU job.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use anyhow::Result;

use super::interrupt;
use super::venv::TuneDir;
use crate::core::recall::model;

pub const TASKPOLICY: &str = "/usr/sbin/taskpolicy";
pub const NICE: &str = "/usr/bin/nice";
pub const QOS: &str = "utility";
pub const NICENESS: &str = "10";
pub(super) const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

pub struct Python {
    command: Command,
}

impl Python {
    pub fn new(program: &Path, tune: &TuneDir) -> Self {
        let mut command = Command::new(TASKPOLICY);
        command
            .args(["-c", QOS, NICE, "-n", NICENESS])
            .arg(program)
            .arg("-I")
            .env_clear()
            .env("PATH", SYSTEM_PATH)
            .env("HOME", tune.root())
            .env("TMPDIR", tune.tmp())
            .env("HF_HOME", tune.join("hf"))
            .env("HF_HUB_DISABLE_TELEMETRY", "1")
            .env("TOKENIZERS_PARALLELISM", "false");
        Self { command }
    }

    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.command.arg(arg);
        self
    }

    pub fn args<I: IntoIterator<Item = S>, S: AsRef<OsStr>>(mut self, args: I) -> Self {
        self.command.args(args);
        self
    }

    /// Ctrl-C stops Python, and this run once Python is gone (`interrupt`).
    pub fn run(mut self, what: &str) -> Result<()> {
        interrupt::shielded(|| model::run(&mut self.command, what))
    }

    #[cfg(test)]
    fn command(&mut self) -> &mut Command {
        &mut self.command
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn python_runs_isolated_in_the_background_with_envais_own_environment() {
        let root = tempfile::tempdir().unwrap();
        let user = std::fs::metadata(root.path()).unwrap().uid();
        let tune = TuneDir::open(&root.path().join("tune"), user).unwrap();
        let mut python = Python::new(Path::new("/venv/bin/python"), &tune).arg("tune.py");
        let command = python.command();
        assert_eq!(command.get_program(), TASKPOLICY);
        let args: Vec<_> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-c",
                "utility",
                NICE,
                "-n",
                "10",
                "/venv/bin/python",
                "-I",
                "tune.py"
            ]
        );

        let envs: Vec<_> = command.get_envs().collect();
        let value = |name: &str| {
            envs.iter()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
        };
        assert_eq!(value("PATH").as_deref(), Some(SYSTEM_PATH));
        for name in ["HOME", "TMPDIR", "HF_HOME"] {
            let place = value(name).unwrap();
            assert!(Path::new(&place).starts_with(tune.root()), "{name}={place}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn nothing_of_the_callers_environment_reaches_python() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let user = std::fs::metadata(root.path()).unwrap().uid();
        let tune = TuneDir::open(&root.path().join("tune"), user).unwrap();
        let fake = root.path().join("python");
        std::fs::write(&fake, "#!/bin/sh\n/usr/bin/env\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut python = Python::new(&fake, &tune);
        let output = python.command().output().unwrap();
        let seen = String::from_utf8_lossy(&output.stdout);
        // Never printed: on a failure it would be the caller's environment.
        assert!(output.status.success(), "the stand-in did not run");
        assert!(
            seen.contains("HF_HUB_DISABLE_TELEMETRY=1"),
            "envai's own variables are set"
        );
        // Cargo sets these for every test; without env_clear they would reach Python.
        assert!(
            !seen.contains("CARGO"),
            "the caller's environment reached Python"
        );
    }
}
