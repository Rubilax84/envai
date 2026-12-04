//! What is particular to Google's Gemini CLI: `GEMINI_CLI_HOME` moves
//! everything it keeps into a `.gemini` folder inside the one it names. Its
//! Google login lies there; the API key a person types to it lies in the
//! Keychain under one name for every profile, unless it is told to keep its
//! secrets in a file, as envai tells it.

use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::agent::{Account, Home, Installable, McpHost, Outside};
use super::identity::{Identity, Login, Logins};
use super::programs::{self, Getting};
use super::servers;
use super::text::printable;

pub const USUAL_DIR: &str = ".gemini";
const PROFILE_PREFIX: &str = ".gemini-";
/// What moves everything Gemini keeps: into its `.gemini`, not into itself.
pub const HOME_VAR: &str = "GEMINI_CLI_HOME";
/// Keeps the API key in the profile, not in the Keychain entry every
/// profile would share.
pub const FILE_STORAGE_VAR: &str = "GEMINI_FORCE_FILE_STORAGE";
/// Would move the Google login into a Keychain entry every profile shares.
pub const KEYCHAIN_LOGIN_VAR: &str = "GEMINI_FORCE_ENCRYPTED_FILE_STORAGE";
const GOOGLE_LOGIN: &str = "oauth_creds.json";
/// The secrets a profile keeps in a file, the API key among them.
const SECRETS: &str = "gemini-credentials.json";
/// Which Google account signed in. No secret is in it.
const ACCOUNTS: &str = "google_accounts.json";
const KEYCHAIN_SERVICE: &str = "gemini-cli-oauth";
/// Its settings, the MCP servers among them.
const SETTINGS_FILE: &str = "settings.json";
/// What Gemini CLI leaves in a folder it has worked from. Antigravity keeps
/// its own beside them in the usual one and leaves none of these.
const MARKS: [&str; 5] = [
    GOOGLE_LOGIN,
    ACCOUNTS,
    SETTINGS_FILE,
    "installation_id",
    "projects.json",
];
/// What Gemini reads a login from before its own: one exported for another
/// profile, or for everything, would sign this one in as somebody else.
const OUTER_LOGINS: [&str; 4] = [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_CLOUD_ACCESS_TOKEN",
];
const BY_GOOGLE: &str = "Google account";
const BY_KEY: &str = "API key";

/// Gemini at work in `profile`, or as it is without envai where there is none.
pub fn command(profile: Option<&Path>, cwd: &Path) -> Command {
    let mut gemini = Command::new(OsStr::new(Gemini.command()));
    gemini.current_dir(cwd).env_remove(HOME_VAR);
    if let Some(profile) = profile {
        gemini
            .env(HOME_VAR, profile)
            .env(FILE_STORAGE_VAR, "true")
            .env_remove(KEYCHAIN_LOGIN_VAR);
        for name in OUTER_LOGINS {
            gemini.env_remove(name);
        }
    }
    gemini
}

pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

/// Where Gemini writes for a profile: the usual one is its own `.gemini`,
/// any other the `.gemini` inside.
pub fn kept_in(profile: &Path, home: &Path) -> PathBuf {
    match profile == usual_profile(home) {
        true => profile.to_path_buf(),
        false => profile.join(USUAL_DIR),
    }
}

/// How the profile is signed in, from which files are there; none is read.
fn signed_in_by(kept: &Path) -> (Login, Option<&'static str>) {
    match Login::of_file(&kept.join(GOOGLE_LOGIN)) {
        Login::Held => (Login::Held, Some(BY_GOOGLE)),
        google => match Login::of_file(&kept.join(SECRETS)) {
            Login::Held => (Login::Held, Some(BY_KEY)),
            key => (google.or(|| key), None),
        },
    }
}

#[derive(Deserialize)]
struct Accounts {
    active: Option<String>,
}

/// The address Gemini noted for the Google account that signed in.
fn address(kept: &Path) -> Option<String> {
    let text = fs::read_to_string(kept.join(ACCOUNTS)).ok()?;
    let accounts: Accounts = serde_json::from_str(&text).ok()?;
    accounts
        .active
        .map(|address| printable(&address))
        .filter(|address| !address.is_empty())
}

fn remove(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("cannot remove {}", file.display()))
        }
        _ => Ok(()),
    }
}

pub struct Gemini;

impl Home for Gemini {
    fn command(&self) -> &'static str {
        "gemini"
    }

    fn title(&self) -> &'static str {
        "Gemini"
    }

    fn is_managed(&self) -> bool {
        false
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> &'static str {
        HOME_VAR
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    /// The home folder names the usual profile, whose `.gemini` lies in it.
    fn named_profile(&self, named: PathBuf, home: &Path) -> PathBuf {
        match named == home {
            true => usual_profile(home),
            false => named,
        }
    }

    fn profile_prefix(&self) -> &'static str {
        PROFILE_PREFIX
    }

    /// A profile made by hand beside the usual one keeps its `.gemini`
    /// inside, as Gemini does with the folder it is told.
    fn is_profile(&self, dir: &Path) -> bool {
        has_marks(&dir.join(USUAL_DIR))
    }

    fn usual_name(&self) -> &'static str {
        "gemini"
    }

    fn kept_prefix(&self) -> &'static str {
        "gemini-"
    }

    /// Somebody who never ran Gemini CLI has nothing of it to see, even
    /// where Antigravity made the folder.
    fn has_usual(&self, home: &Path) -> bool {
        has_marks(&usual_profile(home))
    }
}

fn has_marks(kept: &Path) -> bool {
    MARKS.iter().any(|mark| kept.join(mark).exists())
}

impl Outside for Gemini {
    fn started(&self, profile: Option<&Path>, cwd: &Path) -> Command {
        command(profile, cwd)
    }

    /// Gemini signs in when it starts with no login. It starts in the
    /// profile's own folder: trusting that one opens nothing of the person's.
    fn sign_in(&self, profile: &Path, home: &Path) -> Result<bool> {
        fs::create_dir_all(profile)
            .with_context(|| format!("cannot create {}", profile.display()))?;
        let started = self.at_work(profile, home, profile).status();
        started.context("cannot start Gemini")?;
        Ok(signed_in_by(&kept_in(profile, home)).1.is_some())
    }

    /// Gemini stays open once signed in.
    fn before_sign_in(&self) -> Option<&'static str> {
        Some("Gemini opens: choose how to sign in, then leave it with /quit")
    }

    /// As Gemini signs out: its login goes, and the secrets envai had it
    /// keep in the profile with it.
    fn sign_out(&self, profile: &Path, home: &Path) -> Result<()> {
        let kept = kept_in(profile, home);
        remove(&kept.join(GOOGLE_LOGIN))?;
        remove(&kept.join(SECRETS))
    }

    fn how_signed_in(&self, profile: &Path, home: &Path) -> Result<Option<String>> {
        let (_, how) = signed_in_by(&kept_in(profile, home));
        Ok(how.map(String::from))
    }
}

/// Who signed in, where it was a Google account.
impl Account for Gemini {
    fn identity(&self, profile: &Path, home: &Path, _: &dyn Logins) -> Identity {
        let kept = kept_in(profile, home);
        let (login, how) = signed_in_by(&kept);
        Identity {
            login,
            email: (how == Some(BY_GOOGLE)).then(|| address(&kept)).flatten(),
            ..Default::default()
        }
    }
}

/// Gemini keeps the servers of every folder in the profile's own settings.
/// Its own command comes from npm.
impl Installable for Gemini {
    fn getting(&self) -> Getting {
        Getting {
            command: &["npm", "install", "-g", "@google/gemini-cli"],
            installer_from: programs::NODE,
        }
    }
}

impl McpHost for Gemini {
    fn lists_server(&self, profile: &Path, home: &Path, name: &str) -> bool {
        servers::named_in(&kept_in(profile, home).join(SETTINGS_FILE), name)
    }

    fn add_server(&self, name: &str, command: &[String]) -> Vec<String> {
        let mut args: Vec<String> = ["mcp", "add", "--scope", "user", name]
            .map(Into::into)
            .into();
        args.extend_from_slice(command);
        args
    }

    fn remove_server(&self, name: &str) -> Vec<String> {
        ["mcp", "remove", "--scope", "user", name]
            .map(Into::into)
            .into()
    }
}
