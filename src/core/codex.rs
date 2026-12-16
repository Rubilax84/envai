//! What is particular to OpenAI's Codex CLI: `CODEX_HOME` moves everything
//! it keeps, and its login lies either in that folder or in the Keychain
//! under a name made from the folder's path.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use super::agent::{Account, Beside, Home, Installable, McpHost, Outside, SignsIn};
use super::identity::{Identity, Login, Logins};
use super::outside_live::Watched;
use super::programs::{self, Getting};
use super::text::printable;

pub const USUAL_DIR: &str = ".codex";
const PROFILE_PREFIX: &str = ".codex-";
/// What moves everything Codex keeps into a profile.
pub const HOME_VAR: &str = "CODEX_HOME";
const LOGIN_FILE: &str = "auth.json";
const KEYCHAIN_SERVICE: &str = "Codex Auth";
/// What Codex leaves in a folder it has worked from. A login alone leaves
/// the first two.
const MARKS: [&str; 5] = [LOGIN_FILE, CONFIG_FILE, "log", "sessions", "history.jsonl"];
/// Its settings, the MCP servers among them.
pub const CONFIG_FILE: &str = "config.toml";
const MCP_SERVERS: &str = "mcp_servers";
/// Codex keys its Keychain entry by this much of the path's digest.
const KEY_DIGITS: usize = 16;
/// What Codex reads a login from before its own: one exported for another
/// profile, or for everything, would sign this one in as somebody else.
const OUTER_LOGINS: [&str; 2] = ["CODEX_API_KEY", "OPENAI_API_KEY"];
/// What Codex runs without anybody at work in it: its daemon and servers,
/// and envai's own sign-ins.
const NOBODY_AT_WORK: [&str; 4] = ["app-server", "mcp-server", "login", "logout"];
/// Codex says how it is signed in, and checks nothing over the network.
pub const ASK: [&str; 2] = ["login", "status"];
/// The longest way of signing in that is repeated as Codex says it.
const SAID_AT_MOST: usize = 32;

/// Codex, started by `program`, at work in `profile`, or as it is without
/// envai where there is none.
pub fn command(program: &OsStr, profile: Option<&Path>, cwd: &Path) -> Command {
    let mut codex = Command::new(program);
    codex.current_dir(cwd).env_remove(HOME_VAR);
    if let Some(profile) = profile {
        codex.env(HOME_VAR, profile);
        for name in OUTER_LOGINS {
            codex.env_remove(name);
        }
    }
    codex
}

/// How a profile is signed in, from what `codex login status` printed. A key
/// is told as a key: Codex shows part of it, and none of it is repeated.
pub fn said_login(said: &str) -> Option<String> {
    said.lines().map(str::trim).find_map(|line| {
        if line.starts_with("API key") {
            return Some("API key".into());
        }
        let how = line.strip_prefix("Logged in using ")?;
        let how = printable(how);
        Some(how.chars().take(SAID_AT_MOST).collect())
    })
}

pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

/// The account Codex files the login under, by the folder's real path.
pub fn keychain_account(profile: &Path) -> String {
    let real = profile
        .canonicalize()
        .unwrap_or_else(|_| profile.to_path_buf());
    let digest = hex::encode(Sha256::digest(real.as_os_str().as_encoded_bytes()));
    format!("cli|{}", &digest[..KEY_DIGITS])
}

pub struct Codex;

impl Home for Codex {
    fn command(&self) -> &'static str {
        "codex"
    }

    fn title(&self) -> &'static str {
        "Codex"
    }

    fn is_managed(&self) -> bool {
        false
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> Option<&'static str> {
        Some(HOME_VAR)
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    fn beside(&self) -> Option<Beside> {
        Some(Beside {
            prefix: PROFILE_PREFIX,
            kept: "codex-",
        })
    }

    fn is_profile(&self, dir: &Path) -> bool {
        MARKS.iter().any(|mark| dir.join(mark).exists())
    }

    fn usual_name(&self) -> &'static str {
        "codex"
    }

    /// Somebody who never ran Codex has nothing of it to see.
    fn has_usual(&self, home: &Path) -> bool {
        self.is_profile(&usual_profile(home))
    }
}

impl Outside for Codex {
    fn started(&self, program: &OsStr, profile: Option<&Path>, cwd: &Path) -> Command {
        command(program, profile, cwd)
    }

    fn watched(&self) -> Watched {
        Watched {
            program: self.command(),
            nobody_at_work: &NOBODY_AT_WORK,
        }
    }

    fn how_signed_in(&self, profile: &Path, home: &Path) -> Result<Option<String>> {
        let said = self.at_work(profile, home, home).args(ASK).output();
        let said = said.context("cannot start Codex")?;
        let text = [said.stdout, said.stderr].concat();
        Ok(said_login(&String::from_utf8_lossy(&text)))
    }
}

impl SignsIn for Codex {
    /// Asked from the home folder, where no project's settings are read.
    fn sign_in(&self, profile: &Path, home: &Path) -> Result<bool> {
        let signed_in = self.at_work(profile, home, home).arg("login").status();
        Ok(signed_in.context("cannot start Codex")?.success())
    }

    fn sign_out(&self, profile: &Path, home: &Path) -> Result<()> {
        let signed_out = self.at_work(profile, home, home).arg("logout").status();
        if !signed_out.context("cannot start Codex")?.success() {
            bail!("Codex did not sign out")
        }
        Ok(())
    }
}

/// Who signed in is written only inside the login, which envai never reads:
/// that there is one is all it tells.
impl Account for Codex {
    fn identity(&self, profile: &Path, _: &Path, logins: &dyn Logins) -> Identity {
        let in_a_file = Login::of_file(&profile.join(LOGIN_FILE));
        let account = keychain_account(profile);
        Identity {
            login: in_a_file.or(|| logins.find(KEYCHAIN_SERVICE, Some(&account))),
            ..Default::default()
        }
    }
}

/// Codex keeps its servers as tables of `config.toml` in the profile.
/// Its own command comes from npm.
impl Installable for Codex {
    fn getting(&self) -> Getting {
        Getting {
            command: &["npm", "install", "-g", "@openai/codex"],
            piped_to: None,
            installer_from: programs::NODE,
            lands_in: None,
        }
    }
}

impl McpHost for Codex {
    /// Read as TOML, as Codex reads it: a table written any way TOML
    /// allows counts, a line inside a string or a comment does not.
    fn server_command(&self, profile: &Path, _: &Path, name: &str) -> Option<String> {
        let config = fs::read_to_string(profile.join(CONFIG_FILE)).ok()?;
        let config = toml::from_str::<toml::Table>(&config).ok()?;
        let server = config
            .get(MCP_SERVERS)
            .and_then(toml::Value::as_table)
            .and_then(|servers| servers.get(name))
            .and_then(toml::Value::as_table)?;
        let command = server.get("command").and_then(toml::Value::as_str);
        Some(command.unwrap_or_default().to_owned())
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
