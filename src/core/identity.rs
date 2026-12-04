//! Who a profile is signed in as, whichever agent keeps it: what is known of
//! the account, and whether a login is held at all.

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::process::{Command, Stdio};

const KEYCHAINS: &str = "Library/Keychains";
const SECURITY: &str = "/usr/bin/security";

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
        let found = Command::new(SECURITY)
            .args(["find-generic-password", "-s", service])
            .args(account.iter().flatten())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        Login::of_keychain(found, &self.home.join(KEYCHAINS))
    }
}
