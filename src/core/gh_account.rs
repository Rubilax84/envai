//! Which GitHub account gh uses with a folder of logins, as gh itself tells
//! within a bounded time. envai never reads the token: gh does, and only
//! the account's name comes back.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::bounded;
use super::doctor::{Finding, Verdict};
use super::fsutil::pasteable;
use super::github::{CONFIG_DIR_VAR, OTHER_LOGINS};
use super::text::printable;

/// How long gh may take to answer: a round trip to GitHub.
pub const WAIT: Duration = Duration::from_secs(5);
/// A GitHub login is at most 39 characters; this leaves room for a newline.
const MOST_BYTES: usize = 256;
/// What gh writes once a login is made.
const HOSTS: &str = "hosts.yml";

/// The folder gh keeps its logins in, as gh finds it with nothing said.
pub fn default_dir(home: &Path, xdg_config: Option<OsString>) -> PathBuf {
    match xdg_config.filter(|dir| Path::new(dir).is_absolute()) {
        Some(dir) => PathBuf::from(dir).join("gh"),
        None => home.join(".config/gh"),
    }
}

/// What gh says of a folder of logins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    Login(String),
    NoLogin,
    NoGh,
    /// gh did not answer in time, or answered with no account.
    NoAnswer,
}

/// Asks `gh`, the real one, which account `dir` holds, waiting at most
/// `wait` (doctor gives it `WAIT`). A folder with no login is told without
/// asking.
pub fn ask(gh: Option<&Path>, dir: &Path, wait: Duration) -> Account {
    if !holds_login(dir) {
        return Account::NoLogin;
    }
    let Some(gh) = gh else {
        return Account::NoGh;
    };
    let mut asking = Command::new(gh);
    for other in OTHER_LOGINS {
        asking.env_remove(other);
    }
    asking
        .args(["api", "user", "--jq", ".login"])
        .env(CONFIG_DIR_VAR, dir);
    match bounded::output(&mut asking, wait, MOST_BYTES) {
        Err(error) if error.kind() == ErrorKind::NotFound => Account::NoGh,
        Ok(said) if said.status.success() => {
            let login = printable(String::from_utf8_lossy(&said.stdout).trim());
            match login.is_empty() {
                true => Account::NoAnswer,
                false => Account::Login(login),
            }
        }
        _ => Account::NoAnswer,
    }
}

/// The line `envai doctor` prints for a profile, its folders on `dir`.
/// `own` says the folder is gh's own, not one the profile names.
pub fn finding(account: &Account, dir: &Path, own: bool, home: &Path) -> Finding {
    const TITLE: &str = "gh's GitHub account in its folders";
    let shown = pasteable(dir, home);
    let set = match own {
        true => String::new(),
        false => format!("{CONFIG_DIR_VAR}={shown} "),
    };
    let place = match own {
        true => "gh's own login".to_owned(),
        false => shown.clone(),
    };
    match account {
        Account::Login(login) => Finding::new(Verdict::Good, TITLE, format!("{login}, {place}")),
        Account::NoLogin => Finding::new(
            Verdict::Attention,
            TITLE,
            format!("none in {shown}; sign in: {set}gh auth login"),
        ),
        Account::NoGh => Finding::new(
            Verdict::Attention,
            TITLE,
            "gh is not installed: brew install gh",
        ),
        Account::NoAnswer => Finding::new(
            Verdict::Attention,
            TITLE,
            format!(
                "gh did not tell within {}s; check: {set}gh auth status",
                WAIT.as_secs()
            ),
        ),
    }
}

/// What to run to sign in to `dir`.
pub fn login_command(dir: &Path, home: &Path) -> String {
    format!("{CONFIG_DIR_VAR}={} gh auth login", pasteable(dir, home))
}

/// Whether gh has a login in `dir`.
pub fn holds_login(dir: &Path) -> bool {
    dir.join(HOSTS).is_file()
}
