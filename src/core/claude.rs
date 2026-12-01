//! What is particular to Claude Code: where it keeps a profile and how it
//! remembers who signed in. Another assistant would be another such module.

use std::fs;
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
const ACCOUNT_FILE: &str = ".claude.json";
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

/// Who a profile belongs to, read from what Claude itself wrote there. It
/// takes no process and no network, so every profile can be shown at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    pub signed_in: bool,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// Named for a shared plan only: a person's own is their address again.
    pub company: Option<String>,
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
    fn has(&self, service: &str) -> bool;
}

/// Asks macOS whether the entry exists. The secret itself is never requested.
pub struct Keychain;

impl Logins for Keychain {
    fn has(&self, service: &str) -> bool {
        Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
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
    let account = fs::read(account_file(profile, home))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<AccountFile>(&bytes).ok())
        .and_then(|file| file.oauth_account);
    let Some(account) = account else {
        return Identity::default();
    };
    let kind = account.organization_type.as_deref().unwrap_or_default();
    let shared = matches!(kind, "claude_team" | "claude_enterprise");
    let signed_in =
        profile.join(".credentials.json").is_file() || logins.has(&keychain_service(profile, home));
    Identity {
        signed_in,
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
