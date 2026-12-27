//! A program envai starts to ask it something, with no more of the
//! terminal's environment than it needs to find its home and its login: no
//! key of the shell outranks that login, and none is handed on.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// Where the system's own programs are, which an agent's may run (macOS
/// keeps logins behind `security`).
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const KEPT: [&str; 4] = ["USER", "LOGNAME", "LANG", "TMPDIR"];

/// `program` in `dir`, for the person whose home folder is `home`.
pub fn command(program: &Path, home: &Path, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.current_dir(dir).env_clear();
    command.env("HOME", home).env("PATH", path(program));
    keep(&mut command, &KEPT);
    command
}

/// Hands `names` of this environment on to `command`, those that are set.
pub fn keep(command: &mut Command, names: &[&str]) {
    for name in names {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
}

/// The system's programs and the folder of `program`, where what it is
/// written for may lie beside it.
fn path(program: &Path) -> OsString {
    let mut path = OsString::from(SYSTEM_PATH);
    if let Some(dir) = program.parent() {
        path.push(":");
        path.push(dir);
    }
    path
}
