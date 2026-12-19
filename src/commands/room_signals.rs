//! A room told to stop from outside: by Ctrl-C, by the terminal closing or
//! by `kill`. Its agents run in groups of their own, which no such signal
//! reaches, so envai outlives it for as long as it takes to end them. A
//! signal it was started to ignore, as under `nohup`, stays ignored.

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};

const ENDING: [i32; 4] = [SIGINT, SIGQUIT, SIGTERM, SIGHUP];

/// Whether the room was told to stop.
#[derive(Clone, Default)]
pub struct CalledOff(Arc<AtomicBool>);

impl CalledOff {
    /// From now on such a signal no longer ends envai: it is only told here.
    pub fn by_signal() -> Result<Self> {
        let called = Self::default();
        for signal in ENDING.into_iter().filter(|signal| !is_ignored(*signal)) {
            signal_hook::flag::register(signal, Arc::clone(&called.0))
                .context("cannot catch the signals that end a room")?;
        }
        Ok(called)
    }

    pub fn came(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Whether envai was started to ignore `signal`: what it starts ignores it
/// then too, so a shell that sends it to itself is asked. One that does not
/// ignore it ends by its own trap, so that none leaves a core behind.
fn is_ignored(signal: i32) -> bool {
    let mut shell = Command::new("/bin/sh");
    let script = format!("trap 'exit 1' {signal}; kill -{signal} $$; exit 0");
    shell.args(["-c", &script]);
    shell
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    shell.status().is_ok_and(|status| status.success())
}

#[cfg(test)]
impl CalledOff {
    pub fn call(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}
