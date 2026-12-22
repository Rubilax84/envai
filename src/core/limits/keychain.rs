//! Claude's login as the macOS Keychain keeps it. A locked Keychain may ask
//! the person first and wait for as long as nobody answers, so it is waited
//! for a short while only, and then left alone for some time: the dashboard
//! asks every minute, and would bring the same question back each time.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::core::identity::{SECURITY, STORE_WAIT};
use crate::core::{bounded, claude};

/// How long a profile's Keychain is left alone once it did not answer.
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// The most read of a login: it may hold those of MCP servers too.
const MOST_BYTES: usize = 1024 * 1024;

/// The profiles whose Keychain did not answer, for as long as envai runs.
static PAUSES: Pauses = Pauses::new();

/// What the Keychain holds for `profile`; none where it holds nothing, did
/// not answer in time, or did not a short while ago.
pub fn login(profile: &Path) -> Option<Vec<u8>> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let service = claude::keychain_service(profile, &home);
    let mut asking = Command::new(SECURITY);
    asking.args(["find-generic-password", "-s", &service, "-w"]);
    PAUSES.ask(profile, &mut asking, STORE_WAIT, Instant::now())
}

/// When each profile's Keychain last failed to answer in time.
struct Pauses(Mutex<BTreeMap<PathBuf, Instant>>);

impl Pauses {
    const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    /// What `asking` printed for `profile`, unless its pause still holds at
    /// `now`. The lock is not held while it is asked: profiles are asked
    /// side by side.
    fn ask(
        &self,
        profile: &Path,
        asking: &mut Command,
        limit: Duration,
        now: Instant,
    ) -> Option<Vec<u8>> {
        if self.holds(profile, now) {
            return None;
        }
        match bounded::output(asking, limit, MOST_BYTES) {
            Ok(said) => said.status.success().then_some(said.stdout),
            Err(error) => {
                if error.kind() == ErrorKind::TimedOut {
                    self.locked().insert(profile.to_path_buf(), now);
                }
                None
            }
        }
    }

    fn holds(&self, profile: &Path, now: Instant) -> bool {
        let since = self.locked().get(profile).copied();
        since.is_some_and(|since| now.duration_since(since) < PAUSE)
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, Instant>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_millis(200);

    fn sh(script: &str) -> Command {
        let mut sh = Command::new("/bin/sh");
        sh.args(["-c", script]);
        sh
    }

    #[test]
    fn a_keychain_that_does_not_answer_is_left_alone_for_a_while_and_others_are_asked() {
        let (pauses, now) = (Pauses::new(), Instant::now());
        let (shut, open) = (Path::new("/shut"), Path::new("/open"));
        let asked = |profile, script, at| pauses.ask(profile, &mut sh(script), LIMIT, at);

        assert_eq!(asked(shut, "exec sleep 30", now), None);
        assert!(now.elapsed() < Duration::from_secs(10), "not waited for");
        let still = now + PAUSE - Duration::from_secs(1);
        assert_eq!(asked(shut, "printf x", still), None, "left alone");
        assert_eq!(asked(open, "printf x", still), Some(b"x".to_vec()));
        assert_eq!(asked(shut, "printf x", now + PAUSE), Some(b"x".to_vec()));
    }

    #[test]
    fn a_keychain_that_holds_nothing_is_asked_again_the_next_time() {
        let (pauses, now) = (Pauses::new(), Instant::now());
        let profile = Path::new("/p");
        let asked = |script| pauses.ask(profile, &mut sh(script), STORE_WAIT, now);
        assert_eq!(asked("printf secret; exit 44"), None, "it ended badly");
        assert_eq!(asked("printf x"), Some(b"x".to_vec()));
        let gone = &mut Command::new("/no/such/program");
        assert_eq!(pauses.ask(profile, gone, LIMIT, now), None);
        assert_eq!(asked("printf x"), Some(b"x".to_vec()));
    }
}
