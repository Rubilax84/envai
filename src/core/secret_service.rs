//! Whether Linux's Secret Service (GNOME Keyring, KWallet) holds a login,
//! asked through `secret-tool`, the way the Keychain is asked on a Mac.

use std::path::PathBuf;
use std::process::Command;

use super::identity::{Login, Logins, STORE_WAIT};

pub const SECRET_TOOL: &str = "secret-tool";

/// What a program that keeps a login there names the account by: libsecret's
/// own schema says `account`, the keyring crate of Rust programs `username`.
const ACCOUNT_NAMES: [&str; 2] = ["account", "username"];

/// `secret-tool` where one was found.
pub struct SecretService {
    pub program: Option<PathBuf>,
}

/// `lookup`, not `search`: `search` ends well also when it finds nothing,
/// while `lookup` ends badly then. Both hand the secret to their output,
/// which goes nowhere: envai reads no byte of it. A Secret Service that is
/// not running, not reachable from here, or not there at all, ends badly
/// too, and is a login not held: what Claude Code and Codex keep in a file
/// is told apart as unseen already, and a system with no Secret Service is
/// common and has no login in one. One that does not answer in time, as a
/// locked keyring that asks the person, is unseen.
impl Logins for SecretService {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let Some(program) = &self.program else {
            return Login::Absent;
        };
        let held = |by: Option<(&str, &str)>| {
            let mut asking = Command::new(program);
            asking
                .args(["lookup", "service", service])
                .args(by.iter().flat_map(|(name, account)| [*name, *account]));
            Login::of_store(&mut asking, STORE_WAIT, || Login::Absent)
        };
        match account {
            None => held(None),
            // The next name is asked only where this one is known to hold
            // nothing: a keyring that did not answer would not again.
            Some(account) => ACCOUNT_NAMES
                .iter()
                .map(|name| held(Some((name, account))))
                .find(|login| *login != Login::Absent)
                .unwrap_or(Login::Absent),
        }
    }
}
