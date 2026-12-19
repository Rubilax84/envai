//! Ctrl-C while `--tune`'s Python runs: the child stops, envai lives on to
//! delete what the run wrote, and the run fails. Its own test binary: the
//! test sends SIGINT to the process that runs it. And without Rust's test
//! harness, on the main thread, as envai waits for Python: the harness would
//! wait on a thread of its own while the main one takes the signal, now and
//! then only after the shield is down.
#![cfg(unix)]

use std::os::unix::process::ExitStatusExt;
use std::process::Command;

use envai::core::recall::tune::interrupt::{STOPPED, shielded};
use signal_hook::consts::SIGINT;

/// Interrupts this process as the terminal would, then the child itself,
/// which exits 0 only if its SIGINT was ignored.
const CTRL_C: &str = "kill -INT $PPID; kill -INT $$; exit 0";

fn main() {
    ctrl_c_stops_the_child_and_then_the_run_but_not_envai();
}

fn ctrl_c_stops_the_child_and_then_the_run_but_not_envai() {
    let err = shielded(|| {
        let status = Command::new("/bin/sh").args(["-c", CTRL_C]).status()?;
        assert_eq!(status.signal(), Some(SIGINT), "the child stops: {status}");
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.to_string(), STOPPED);

    let quiet = shielded(|| Ok(Command::new("/bin/sh").args(["-c", "exit 3"]).status()?));
    assert_eq!(
        quiet.unwrap().code(),
        Some(3),
        "a run without Ctrl-C keeps its own result"
    );
    let failed = shielded::<()>(|| anyhow::bail!("python failed")).unwrap_err();
    assert_eq!(failed.to_string(), "python failed");
}
