//! envai itself: is there a newer one, and how does it take this one's place.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::fsutil::temp_sibling;
use super::install::sha256_of;
use super::net;
use super::newest::{Known, Newest, version_said};
use super::os::Os;
use super::paths::Paths;
use super::release::Version;

const FORMULA: &str = "rubilax84/tap/envai";
const RELEASES: &str = "https://gitlab.com/dryaglin.andrei/envai/-/releases";
/// Several times what it is: a wrong answer must not fill the disk.
const MOST: u64 = 200 * 1024 * 1024;

/// Where envai comes from.
pub trait OwnReleases: Newest {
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

impl Newest for GitLab {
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
}

impl OwnReleases for GitLab {
    fn checksum(&self, version: &Version) -> Result<String> {
        let file = own_asset()?;
        let address = format!("{RELEASES}/v{version}/downloads/{file}.sha256");
        sum_in(&net::text(&self.agent, &address)?)
    }

    fn open(&self, version: &Version) -> Result<Box<dyn Read>> {
        let file = own_asset()?;
        let address = format!("{RELEASES}/v{version}/downloads/{file}");
        let response = self.agent.get(&address).call();
        let response = response.with_context(|| format!("cannot download {address}"))?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// The file of a release that runs on `os` and `arch` (as Rust names it):
/// one for both kinds of Mac, keeping the name older envais upgrade from, and
/// one static program for each kind of Linux, whatever its distribution.
pub fn asset(os: Os, arch: &str) -> Result<&'static str> {
    Ok(match (os, arch) {
        (Os::Mac, "aarch64" | "x86_64") => "envai-macos",
        (Os::Linux, "x86_64") => "envai-linux-x64",
        (Os::Linux, "aarch64") => "envai-linux-arm64",
        (os, arch) => bail!("no envai is published for {arch} on {os:?}"),
    })
}

/// The file of a release this envai is built from.
fn own_asset() -> Result<&'static str> {
    asset(Os::here(), std::env::consts::ARCH)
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
    version_said(program, "envai")
}

/// What was found out about envai's newest version.
pub fn known(paths: &Paths) -> Known {
    Known::at(paths.cache_dir.join("newest"))
}
