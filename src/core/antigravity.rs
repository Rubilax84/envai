//! What is particular to Google's Antigravity CLI, `agy`: it keeps everything
//! in `~/.gemini/antigravity-cli`, which no variable moves, the MCP servers of
//! every folder in `~/.gemini/config/mcp_config.json`, and its Google login
//! once for the whole Mac: a file of that folder since 1.5, one Keychain entry
//! before. So it has its usual profile alone: a second would share the first
//! one's login.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use super::agent::{Account, Beside, Home, Installable, McpHost, Outside};
use super::identity::{self, Identity, Logins, SystemLogins};
use super::outside_live::Watched;
use super::programs::Getting;
use super::servers;

pub const COMMAND: &str = "agy";
const USUAL_DIR: &str = ".gemini/antigravity-cli";
/// The MCP servers of every folder, which Antigravity's other tools read too.
pub const MCP_CONFIG: &str = ".gemini/config/mcp_config.json";
/// The rules it gives every conversation, whatever the folder.
pub const GLOBAL_RULES: &str = ".gemini/GEMINI.md";
/// The skills it gives every conversation, whatever the folder.
pub const GLOBAL_SKILLS: &str = ".gemini/config/skills";
/// The file its Google login lies in since 1.5, in its usual profile.
pub const TOKEN_FILE: &str = "antigravity-oauth-token";
/// The Keychain entry it lay in before.
pub const KEYCHAIN_SERVICE: &str = "gemini";
pub const KEYCHAIN_ACCOUNT: &str = "antigravity";
/// What Antigravity leaves in a folder it has worked from.
const MARKS: [&str; 4] = [
    "settings.json",
    "installation_id",
    "history.jsonl",
    "conversations",
];
const BY_GOOGLE: &str = "Google account";
/// What `agy` is asked to do with nobody at work in it: its servers and
/// daemon, and commands that end as soon as they have answered.
const NOBODY_AT_WORK: [&str; 15] = [
    "acp",
    "agent",
    "agents",
    "changelog",
    "conversations",
    "help",
    "install",
    "mcp",
    "mic-serve",
    "models",
    "plugin",
    "plugins",
    "remote-control",
    "update",
    "usage",
];
/// Its own installer, fetched from Google, which puts `agy` in `~/.local/bin`.
pub const GETTING: Getting = Getting {
    command: &["curl", "-fsSL", "https://antigravity.google/cli/install.sh"],
    piped_to: Some("bash"),
    installer_from: "https://curl.se",
    lands_in: Some(".local/bin"),
};

pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

/// Whether it holds a login; the login itself is never read. A token file
/// with something in it is one; without it, the Keychain entry of the
/// versions before 1.5 is asked.
fn login(home: &Path, logins: &dyn Logins) -> identity::Login {
    let file = usual_profile(home).join(TOKEN_FILE);
    if std::fs::metadata(file).is_ok_and(|kept| kept.is_file() && kept.len() > 0) {
        return identity::Login::Held;
    }
    logins.find(KEYCHAIN_SERVICE, Some(KEYCHAIN_ACCOUNT))
}

/// How it is signed in, where it is: only with a Google account is it kept.
pub fn signed_in_with(login: identity::Login) -> Option<String> {
    (login == identity::Login::Held).then(|| BY_GOOGLE.into())
}

pub struct Antigravity;

impl Home for Antigravity {
    fn command(&self) -> &'static str {
        COMMAND
    }

    fn title(&self) -> &'static str {
        "Antigravity"
    }

    fn is_managed(&self) -> bool {
        false
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> Option<&'static str> {
        None
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    fn beside(&self) -> Option<Beside> {
        None
    }

    fn is_profile(&self, dir: &Path) -> bool {
        MARKS.iter().any(|mark| dir.join(mark).exists())
    }

    fn usual_name(&self) -> &'static str {
        "antigravity"
    }

    /// Somebody who never ran Antigravity has nothing of it to see.
    fn has_usual(&self, home: &Path) -> bool {
        self.is_profile(&usual_profile(home))
    }
}

impl Outside for Antigravity {
    /// There is no profile but the usual one to start it in.
    fn started(&self, program: &OsStr, _: Option<&Path>, cwd: &Path) -> Command {
        let mut agy = Command::new(program);
        agy.current_dir(cwd);
        agy
    }

    fn watched(&self) -> Watched {
        Watched {
            program: COMMAND,
            nobody_at_work: &NOBODY_AT_WORK,
        }
    }

    fn how_signed_in(&self, _: &Path, home: &Path) -> Result<Option<String>> {
        Ok(signed_in_with(login(home, &SystemLogins::here(home))))
    }
}

/// Who signed in is written only inside the login, which envai never reads:
/// that there is one is all it tells.
impl Account for Antigravity {
    fn identity(&self, _: &Path, home: &Path, logins: &dyn Logins) -> Identity {
        Identity {
            login: login(home, logins),
            ..Default::default()
        }
    }
}

impl Installable for Antigravity {
    fn getting(&self) -> Getting {
        GETTING
    }
}

/// Its servers are those of every folder, kept outside its own.
impl McpHost for Antigravity {
    fn server_command(&self, _: &Path, home: &Path, name: &str) -> Option<String> {
        servers::command_in(&home.join(MCP_CONFIG), name)
    }

    fn add_server(&self, name: &str, command: &[String]) -> Vec<String> {
        let mut args: Vec<String> = ["mcp", "add", name, "--"].map(Into::into).into();
        args.extend_from_slice(command);
        args
    }

    fn remove_server(&self, name: &str) -> Vec<String> {
        ["mcp", "remove", name].map(Into::into).into()
    }
}
