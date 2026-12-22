//! Who a profile is signed in as, whichever agent keeps it: what is known of
//! the account, and whether a login is held at all.

use std::ffi::OsString;
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::bounded;
use super::os::Os;
use super::programs;
use super::secret_service::{SECRET_TOOL, SecretService};

const KEYCHAINS: &str = "Library/Keychains";
pub(crate) const SECURITY: &str = "/usr/bin/security";
/// The longest the system's store of logins is waited for: a store that is
/// locked may ask the person first, and nobody may be there to answer.
pub(crate) const STORE_WAIT: Duration = Duration::from_secs(5);

/// Who a profile belongs to, read from what its agent wrote there. It takes
/// no process and no network, so every profile can be shown at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    pub login: Login,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// Named for a shared plan only: a person's own is their address again.
    pub company: Option<String>,
}

/// Is there a login? An agent that may not see the Keychain, as under
/// `confine`, gets the answer of one that has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Login {
    Held,
    #[default]
    Absent,
    Unseen,
}

pub const UNSEEN: &str = "login cannot be seen from here";

impl Login {
    pub fn known(self) -> Option<bool> {
        match self {
            Login::Held => Some(true),
            Login::Absent => Some(false),
            Login::Unseen => None,
        }
    }

    /// What was read without the right to: nothing can be said of it.
    pub fn of_unread(error: &Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Login::Unseen,
            _ => Login::Absent,
        }
    }

    /// A login an agent keeps in a file is there when the file is. The file
    /// itself is never opened.
    pub fn of_file(path: &Path) -> Self {
        match fs::metadata(path) {
            Ok(found) if found.is_file() => Login::Held,
            Ok(_) => Login::Absent,
            Err(error) => Login::of_unread(&error),
        }
    }

    /// macOS says that nothing was found also when it may not be looked for.
    pub fn of_keychain(found: bool, dir: &Path) -> Self {
        match (found, fs::read_dir(dir)) {
            (true, _) => Login::Held,
            (false, Ok(_)) => Login::Absent,
            (false, Err(error)) => Login::of_unread(&error),
        }
    }

    /// Whether `asking` a store ended well, as it does where the login is
    /// held; unseen when it did not answer within `limit`. Where it ended
    /// badly, or could not be started, `other` says what that means there.
    pub(super) fn of_store(
        asking: &mut Command,
        limit: Duration,
        other: impl FnOnce() -> Self,
    ) -> Self {
        match bounded::status(asking, limit) {
            Ok(status) if status.success() => Login::Held,
            Err(error) if error.kind() == ErrorKind::TimedOut => Login::Unseen,
            _ => other(),
        }
    }

    /// Kept in either place is kept; unseen in either may be there.
    pub fn or(self, other: impl FnOnce() -> Self) -> Self {
        match self {
            Login::Held => self,
            Login::Absent => other(),
            Login::Unseen => match other() {
                Login::Held => Login::Held,
                _ => Login::Unseen,
            },
        }
    }
}

impl Identity {
    pub fn signed_in(&self) -> bool {
        self.login == Login::Held
    }
}

/// Whether the system still holds a login under this name, and, where an
/// agent keeps several under one name, under this account.
pub trait Logins: Sync {
    fn find(&self, service: &str, account: Option<&str>) -> Login;
}

/// Asks macOS whether the entry exists. The secret itself is never requested.
pub struct Keychain<'a> {
    pub home: &'a Path,
}

impl Logins for Keychain<'_> {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let account = account.map(|account| ["-a", account]);
        let mut asking = Command::new(SECURITY);
        asking
            .args(["find-generic-password", "-s", service])
            .args(account.iter().flatten());
        Login::of_store(&mut asking, STORE_WAIT, || {
            Login::of_keychain(false, &self.home.join(KEYCHAINS))
        })
    }
}

/// Where a person finds the logins the system keeps, to delete one by hand.
pub fn store_name(os: Os) -> &'static str {
    match os {
        Os::Mac => "Keychain Access",
        Os::Linux => "the keyring (Passwords and Keys, or KWallet)",
    }
}

/// The system's own store of logins: the Keychain on a Mac, the Secret
/// Service on Linux.
pub enum SystemLogins<'a> {
    Keychain(Keychain<'a>),
    SecretService(SecretService),
}

impl<'a> SystemLogins<'a> {
    /// This system's, `secret-tool` looked for on `PATH`.
    pub fn here(home: &'a Path) -> Self {
        Self::of(Os::here(), home, std::env::var_os("PATH"))
    }

    /// `path` is the `PATH` variable, read on Linux alone.
    pub fn of(os: Os, home: &'a Path, path: Option<OsString>) -> Self {
        match os {
            Os::Mac => Self::Keychain(Keychain { home }),
            Os::Linux => Self::SecretService(SecretService {
                program: programs::find(SECRET_TOOL, path, &[]),
            }),
        }
    }
}

impl Logins for SystemLogins<'_> {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        match self {
            Self::Keychain(keychain) => keychain.find(service, account),
            Self::SecretService(secrets) => secrets.find(service, account),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_that_does_not_answer_is_unseen_not_empty() {
        let asked = |script, limit| {
            let mut sh = Command::new("/bin/sh");
            sh.args(["-c", script]);
            Login::of_store(&mut sh, limit, || Login::Absent)
        };
        let late = asked("exec sleep 30", Duration::from_millis(100));
        assert_eq!(late, Login::Unseen);
        assert_eq!(asked("exit 0", STORE_WAIT), Login::Held);
        assert_eq!(asked("exit 1", STORE_WAIT), Login::Absent);
        let gone = &mut Command::new("/no/such/program");
        let gone = Login::of_store(gone, STORE_WAIT, || Login::Absent);
        assert_eq!(gone, Login::Absent, "it could not be started");
    }
}
