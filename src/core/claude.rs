//! What is particular to Claude Code: where it keeps a profile and how it
//! remembers who signed in. Another assistant would be another such module.

use std::fs;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::text::printable;

pub const USUAL_DIR: &str = ".claude";
pub const PROFILE_PREFIX: &str = ".claude-";
/// Where Claude keeps what it writes in passing. Unless told otherwise, all
/// sessions of a user keep it in one place.
pub const TEMP_DIR_VAR: &str = "CLAUDE_CODE_TMPDIR";
/// What Claude tells a command that it runs in its sandbox.
pub const SANDBOX_VAR: &str = "SANDBOX_RUNTIME";
const ACCOUNT_FILE: &str = ".claude.json";
const KEYCHAINS: &str = "Library/Keychains";
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

/// Who a profile belongs to, read from what Claude itself wrote there. It
/// takes no process and no network, so every profile can be shown at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    pub login: Login,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// Named for a shared plan only: a person's own is their address again.
    pub company: Option<String>,
}

/// Is there a login? A Claude that may not see the Keychain, as under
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
    fn of_unread(error: &Error) -> Self {
        match error.kind() {
            ErrorKind::PermissionDenied => Login::Unseen,
            _ => Login::Absent,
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
    fn or(self, other: impl FnOnce() -> Self) -> Self {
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

/// The places sessions share, under both names of the system's.
pub fn shared_temp(user: u32) -> Vec<PathBuf> {
    let names = ["claude".to_owned(), format!("claude-{user}")];
    let dirs = ["/tmp", "/private/tmp"].map(Path::new);
    let under = |dir: &Path| names.iter().map(|name| dir.join(name)).collect::<Vec<_>>();
    dirs.into_iter().flat_map(under).collect()
}

/// Whether the system still holds a login under this name.
pub trait Logins: Sync {
    fn find(&self, service: &str) -> Login;
}

/// Asks macOS whether the entry exists. The secret itself is never requested.
pub struct Keychain<'a> {
    pub home: &'a Path,
}

impl Logins for Keychain<'_> {
    fn find(&self, service: &str) -> Login {
        let found = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        Login::of_keychain(found, &self.home.join(KEYCHAINS))
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountFile {
    oauth_account: Option<OauthAccount>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OauthAccount {
    email_address: Option<String>,
    organization_name: Option<String>,
    organization_type: Option<String>,
    organization_rate_limit_tier: Option<String>,
}

pub fn identity(profile: &Path, home: &Path, logins: &dyn Logins) -> Identity {
    let account = match fs::read(account_file(profile, home)) {
        Ok(bytes) => serde_json::from_slice::<AccountFile>(&bytes).ok(),
        Err(error) => {
            return Identity {
                login: Login::of_unread(&error),
                ..Default::default()
            };
        }
    };
    let Some(account) = account.and_then(|file| file.oauth_account) else {
        return Identity::default();
    };
    let kind = account.organization_type.as_deref().unwrap_or_default();
    let shared = matches!(kind, "claude_team" | "claude_enterprise");
    let in_a_file = match fs::metadata(profile.join(".credentials.json")) {
        Ok(found) if found.is_file() => Login::Held,
        Ok(_) => Login::Absent,
        Err(error) => Login::of_unread(&error),
    };
    Identity {
        login: in_a_file.or(|| logins.find(&keychain_service(profile, home))),
        plan: plan(kind, account.organization_rate_limit_tier.as_deref()),
        company: account
            .organization_name
            .filter(|_| shared)
            .map(|name| printable(&name)),
        email: account.email_address.map(|email| printable(&email)),
    }
}

/// The usual profile is the one Claude takes when nothing is said.
pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

pub fn is_profile(dir: &Path) -> bool {
    dir.join(ACCOUNT_FILE).is_file()
}

/// Only the usual profile's file lies beside it instead of inside.
pub fn account_file(profile: &Path, home: &Path) -> PathBuf {
    if profile == usual_profile(home) {
        home.join(ACCOUNT_FILE)
    } else {
        profile.join(ACCOUNT_FILE)
    }
}

fn keychain_service(profile: &Path, home: &Path) -> String {
    if profile == usual_profile(home) {
        return KEYCHAIN_SERVICE.into();
    }
    let hash = Sha256::digest(profile.as_os_str().as_encoded_bytes());
    format!("{KEYCHAIN_SERVICE}-{}", hex::encode(&hash[..4]))
}

fn plan(kind: &str, tier: Option<&str>) -> Option<String> {
    let name = match kind {
        "claude_pro" => "Pro",
        "claude_max" => "Max",
        "claude_team" => "Team",
        "claude_enterprise" => "Enterprise",
        _ => return None,
    };
    let times = tier
        .filter(|_| kind == "claude_max")
        .and_then(|tier| tier.rsplit('_').next())
        .filter(|times| times.ends_with('x') && times[..times.len() - 1].parse::<u8>().is_ok());
    Some(match times {
        Some(times) => format!("{name} {times}"),
        None => name.into(),
    })
}
