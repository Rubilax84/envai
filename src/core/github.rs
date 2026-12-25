//! A GitHub login of a profile's own: its Claude sees that one and no other,
//! and git pushes with it.

use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::nest::Nest;
use super::plain_file;
use super::text::printable;

pub const CONFIG_DIR_VAR: &str = "GH_CONFIG_DIR";

/// What would put another login in front of the profile's own.
pub const OTHER_LOGINS: [&str; 5] = [
    CONFIG_DIR_VAR,
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// Settings git takes from the environment are counted, so ours go after
/// whatever the shell gave already.
pub const COUNT_VAR: &str = "GIT_CONFIG_COUNT";

/// git asks gh for the password and goes there over https, as the key in
/// ~/.ssh may be another account's or out of reach.
const GIT_SETTINGS: [(&str, &str); 4] = [
    ("credential.https://github.com.helper", ""),
    (
        "credential.https://github.com.helper",
        "!gh auth git-credential",
    ),
    ("url.https://github.com/.insteadOf", "git@github.com:"),
    ("url.https://github.com/.insteadOf", "ssh://git@github.com/"),
];

/// gh keeps the profile's login here, in a file rather than the Keychain,
/// which a confined session cannot reach.
pub fn dir(nest: &Nest) -> PathBuf {
    nest.dir().join("gh")
}

/// Forgets the login on this Mac. The token stays valid on GitHub until it is
/// revoked there.
pub fn forget(nest: &Nest) -> io::Result<bool> {
    match fs::remove_dir_all(dir(nest)) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// A profile's GitHub login, once gh has written it down.
pub struct Login {
    dir: PathBuf,
}

impl Login {
    pub fn of(nest: &Nest) -> Option<Self> {
        let dir = dir(nest);
        dir.join("hosts.yml").is_file().then_some(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The GitHub user it is, as gh wrote it down.
    pub fn user(&self) -> Option<String> {
        let text = plain_file::text(&self.dir.join("hosts.yml")).ok()?;
        text.lines()
            .find_map(|line| line.trim().strip_prefix("user:"))
            .map(|name| printable(name.trim()))
            .filter(|name| !name.is_empty())
    }

    /// What the profile's Claude is given, after the shell's own git settings.
    pub fn env(&self, shell_count: Option<&str>) -> Vec<(OsString, OsString)> {
        let first = shell_count
            .and_then(|count| count.parse::<usize>().ok())
            .unwrap_or(0);
        let mut env = vec![(CONFIG_DIR_VAR.into(), self.dir.clone().into_os_string())];
        for (at, (key, value)) in GIT_SETTINGS.iter().enumerate() {
            env.push((
                format!("GIT_CONFIG_KEY_{}", first + at).into(),
                (*key).into(),
            ));
            env.push((
                format!("GIT_CONFIG_VALUE_{}", first + at).into(),
                (*value).into(),
            ));
        }
        let count = first + GIT_SETTINGS.len();
        env.push((COUNT_VAR.into(), count.to_string().into()));
        env
    }

    /// A variable of the shell that would bring another login in.
    pub fn hides(name: &str) -> bool {
        OTHER_LOGINS.contains(&name)
    }
}

/// What gh and git reach on GitHub.
const SITES: [&str; 2] = ["github.com", "api.github.com"];

/// Which of them a confined profile's list of sites leaves out.
pub fn unreachable(sites: &[String]) -> Vec<&'static str> {
    let covers = |site: &str, host: &str| match site.strip_prefix("*.") {
        Some(parent) => host.ends_with(&format!(".{parent}")),
        None => site == host,
    };
    SITES
        .into_iter()
        .filter(|host| !sites.iter().any(|site| covers(site, host)))
        .collect()
}
