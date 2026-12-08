//! Ctrl-C while Python runs. The terminal sends SIGINT to the whole
//! foreground group, so Python gets it and stops by itself; envai has to
//! outlive it, or the pairs and the weights stay on disk. While a child runs,
//! SIGINT here only raises a flag, through `signal-hook`: a handler, not
//! `SIG_IGN`, which the child would inherit across `exec` and so never stop.
//! When the child is gone the run fails, and the scratch folders are deleted
//! as it unwinds. Outside a shielded call, Ctrl-C ends envai as it always did.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow, bail};
use signal_hook::consts::SIGINT;

pub const STOPPED: &str = "stopped by Ctrl-C; what this run wrote is deleted";

struct Flags {
    /// SIGINT ends envai, as it does without a handler.
    ends_envai: Arc<AtomicBool>,
    caught: Arc<AtomicBool>,
}

static FLAGS: Mutex<Option<&'static Flags>> = Mutex::new(None);

/// The handlers, registered once for the process.
fn flags() -> Result<&'static Flags> {
    let mut slot = FLAGS
        .lock()
        .map_err(|_| anyhow!("the Ctrl-C flags are poisoned"))?;
    if let Some(flags) = *slot {
        return Ok(flags);
    }
    let flags = Flags {
        ends_envai: Arc::new(AtomicBool::new(true)),
        caught: Arc::new(AtomicBool::new(false)),
    };
    signal_hook::flag::register_conditional_default(SIGINT, Arc::clone(&flags.ends_envai))
        .context("cannot catch Ctrl-C")?;
    signal_hook::flag::register(SIGINT, Arc::clone(&flags.caught))
        .context("cannot catch Ctrl-C")?;
    let flags: &'static Flags = Box::leak(Box::new(flags));
    *slot = Some(flags);
    Ok(flags)
}

/// Gives Ctrl-C back its usual effect however the shielded call ends.
struct Lowered(&'static Flags);

impl Drop for Lowered {
    fn drop(&mut self) {
        self.0.ends_envai.store(true, Ordering::SeqCst);
    }
}

/// Runs `child` (which waits for a child process) with Ctrl-C shielded from
/// envai; a Ctrl-C meanwhile makes it an error once `child` returns.
pub fn shielded<T>(child: impl FnOnce() -> Result<T>) -> Result<T> {
    let flags = flags()?;
    flags.caught.store(false, Ordering::SeqCst);
    flags.ends_envai.store(false, Ordering::SeqCst);
    let lowered = Lowered(flags);
    let result = child();
    drop(lowered);
    if flags.caught.swap(false, Ordering::SeqCst) {
        bail!(STOPPED);
    }
    result
}
