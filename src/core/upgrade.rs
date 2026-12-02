//! envai itself: is there a newer one, and how does it take this one's place.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};

use super::fsutil::{private_dir, temp_sibling, when_not_busy, write_atomic};
use super::install::sha256_of;
use super::net;
use super::paths::Paths;
use super::release::Version;

/// Keeps envai from asking by itself whether there is a newer one.
pub const SILENCE_VAR: &str = "ENVAI_NO_UPDATE_CHECK";
const FORMULA: &str = "rubilax84/tap/envai";
const RELEASES: &str = "https://gitlab.com/dryaglin.andrei/envai/-/releases";
const FILE: &str = "envai-macos";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Several times what it is: a wrong answer must not fill the disk.
const MOST: u64 = 200 * 1024 * 1024;

/// Where envai comes from.
pub trait OwnReleases {
    fn newest(&self) -> Result<Version>;
    fn checksum(&self, version: &Version) -> Result<String>;
    fn open(&self, version: &Version) -> Result<Box<dyn Read>>;
}

pub struct GitLab {
    agent: ureq::Agent,
}

impl Default for GitLab {
    fn default() -> Self {
        Self {
            agent: net::careful().build().into(),
        }
    }
}

impl OwnReleases for GitLab {
    /// The address of the newest release leads to the one that has its name.
    fn newest(&self) -> Result<Version> {
        let asked = format!("{RELEASES}/permalink/latest");
        let config = net::careful()
            .max_redirects(0)
            .max_redirects_will_error(false);
        let response = ureq::Agent::from(config.build())
            .get(&asked)
            .call()
            .with_context(|| format!("cannot reach {asked}"))?;
        let to = response.headers().get("location");
        version_in(to.and_then(|to| to.to_str().ok()).unwrap_or_default())
    }

    fn checksum(&self, version: &Version) -> Result<String> {
        let address = format!("{RELEASES}/v{version}/downloads/{FILE}.sha256");
        sum_in(&net::text(&self.agent, &address)?)
    }

    fn open(&self, version: &Version) -> Result<Box<dyn Read>> {
        let address = format!("{RELEASES}/v{version}/downloads/{FILE}");
        let response = self.agent.get(&address).call();
        let response = response.with_context(|| format!("cannot download {address}"))?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

pub fn version_in(address: &str) -> Result<Version> {
    let version = address.strip_prefix(RELEASES).unwrap_or_default();
    let version = version.strip_prefix("/v").unwrap_or_default();
    version
        .parse()
        .context("GitLab does not say which envai is the newest")
}

pub fn sum_in(text: &str) -> Result<String> {
    let sum = text.split_whitespace().next().unwrap_or_default();
    if sum.len() != 64 || !sum.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        bail!("the release has no checksum; nothing was installed")
    }
    Ok(sum.into())
}

/// Who put this envai here: the one who replaces it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    File(PathBuf),
    Brew { prefix: PathBuf },
    Cargo,
}

impl Place {
    /// `program` under its real name: Homebrew's is a link.
    pub fn of(program: &Path, home: &Path) -> Self {
        let cellar = program
            .ancestors()
            .find(|dir| dir.ends_with("Cellar/envai"));
        match cellar.and_then(|cellar| cellar.ancestors().nth(2)) {
            Some(prefix) => Self::Brew {
                prefix: prefix.into(),
            },
            None if program.starts_with(home.join(".cargo")) => Self::Cargo,
            None => Self::File(program.into()),
        }
    }

    /// Puts the newer one in, and says what to start from now on.
    pub fn replace(&self, releases: &dyn OwnReleases, version: &Version) -> Result<PathBuf> {
        match self {
            Self::File(file) => {
                replace_file(file, releases, version)?;
                Ok(file.clone())
            }
            Self::Brew { prefix } => {
                brew_upgrade(&prefix.join("bin/brew"))?;
                let program = prefix.join("bin/envai");
                if !is(&program, version)? {
                    bail!("Homebrew does not have envai {version} yet. Try again in an hour")
                }
                Ok(program)
            }
            Self::Cargo => bail!(
                "this envai was built by cargo. Build {version} the same way: \
                 cargo install --locked envai@{version}"
            ),
        }
    }
}

/// What it did not need to remove, it must not: somebody else may use it.
fn brew_upgrade(brew: &Path) -> Result<()> {
    for args in [&["update", "--quiet"][..], &["upgrade", FORMULA]] {
        let mut step = Command::new(brew);
        let step = step.args(args).env("HOMEBREW_NO_AUTOREMOVE", "1");
        if !step.status().context("cannot run brew")?.success() {
            bail!("brew {} failed", args.join(" "))
        }
    }
    Ok(())
}

/// The rename takes one step, even while the program is running.
fn replace_file(file: &Path, releases: &dyn OwnReleases, version: &Version) -> Result<()> {
    let sum = releases.checksum(version)?;
    let next = temp_sibling(file);
    let placed = fetch(&next, releases, version)
        .and_then(|()| check(&next, &sum, version))
        .and_then(|()| {
            fs::rename(&next, file).with_context(|| format!("cannot write {}", file.display()))
        });
    if placed.is_err() {
        let _ = fs::remove_file(&next);
    }
    placed
}

fn fetch(to: &Path, releases: &dyn OwnReleases, version: &Version) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    let mut file = options
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(to)
        .with_context(|| format!("cannot write to {}", to.with_file_name("").display()))?;
    let mut body = releases.open(version)?.take(MOST);
    io::copy(&mut body, &mut file).context("the download was cut off")?;
    file.sync_all()?;
    Ok(())
}

fn check(file: &Path, sum: &str, version: &Version) -> Result<()> {
    if sha256_of(file)? != sum {
        bail!("the download does not match its checksum; nothing was installed")
    }
    fs::set_permissions(file, fs::Permissions::from_mode(0o755))?;
    if !is(file, version).context("nothing was installed")? {
        bail!("the download is not envai {version}; nothing was installed")
    }
    Ok(())
}

fn is(program: &Path, version: &Version) -> Result<bool> {
    Ok(version_of(program)?.as_ref() == Some(version))
}

/// The version `program` says it is, if it says it as envai does.
pub fn version_of(program: &Path) -> Result<Option<Version>> {
    let said = when_not_busy(|| Command::new(program).arg("--version").output());
    let said = said.with_context(|| format!("this Mac cannot run {}", program.display()))?;
    let said = String::from_utf8_lossy(&said.stdout);
    let version = said.trim().strip_prefix("envai ");
    Ok(version.and_then(|version| version.parse().ok()))
}

/// What was found out about the newest version, kept so that nobody is asked
/// more than once a day.
pub struct Known {
    file: PathBuf,
}

impl Known {
    pub fn of(paths: &Paths) -> Self {
        Self {
            file: paths.cache_dir.join("newest"),
        }
    }

    /// The newest there is, if it is newer than `current`.
    pub fn newer_than(&self, current: &Version) -> Option<Version> {
        let newest: Version = fs::read_to_string(&self.file).ok()?.trim().parse().ok()?;
        (newest > *current).then_some(newest)
    }

    /// An answer of the future is as good as none: the clock was moved.
    pub fn is_stale(&self, now: SystemTime) -> bool {
        let told = fs::metadata(&self.file).and_then(|file| file.modified());
        let age = told.ok().and_then(|told| now.duration_since(told).ok());
        age.is_none_or(|age| age >= DAY)
    }

    /// No answer is kept too, as what was known: without a network each start
    /// would ask again.
    pub fn learn(&self, releases: &dyn OwnReleases) -> Result<Version> {
        let answer = releases.newest();
        let kept = match &answer {
            Ok(version) => version.to_string(),
            Err(_) => fs::read_to_string(&self.file).unwrap_or_default(),
        };
        if let Some(dir) = self.file.parent() {
            private_dir(dir)?;
        }
        write_atomic(&self.file, kept.as_bytes())?;
        answer
    }
}
