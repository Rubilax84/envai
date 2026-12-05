//! Whether Linux's Secret Service (GNOME Keyring, KWallet) holds a login,
//! asked through `secret-tool`, the way the Keychain is asked on a Mac.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::identity::{Login, Logins};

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
/// common and has no login in one.
impl Logins for SecretService {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let Some(program) = &self.program else {
            return Login::Absent;
        };
        let held = |by: Option<(&str, &str)>| {
            Command::new(program)
                .args(["lookup", "service", service])
                .args(by.iter().flat_map(|(name, account)| [*name, *account]))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        let found = match account {
            None => held(None),
            Some(account) => ACCOUNT_NAMES.iter().any(|name| held(Some((name, account)))),
        };
        match found {
            true => Login::Held,
            false => Login::Absent,
        }
    }
}
