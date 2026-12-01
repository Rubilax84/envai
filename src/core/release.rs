use std::fmt;
use std::io::Read;
use std::str::FromStr;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A version that is safe to put into a path or an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(String);

impl Version {
    fn numbers(&self) -> Vec<u64> {
        let numbers = self.0.split('-').next().unwrap_or_default();
        numbers
            .split('.')
            .map(|part| part.parse().unwrap_or(u64::MAX))
            .collect()
    }
}

/// 2.1.99 comes before 2.1.100.
impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.numbers(), &self.0).cmp(&(other.numbers(), &other.0))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl FromStr for Version {
    type Err = anyhow::Error;

    fn from_str(raw: &str) -> Result<Self> {
        let (numbers, suffix) = match raw.split_once('-') {
            Some((numbers, suffix)) => (numbers, Some(suffix)),
            None => (raw, None),
        };
        let parts: Vec<&str> = numbers.split('.').collect();
        let numeric = parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        let plain = suffix.is_none_or(|s| {
            !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
        if numeric && plain {
            Ok(Self(raw.into()))
        } else {
            bail!("'{raw}' is not a version")
        }
    }
}

impl TryFrom<String> for Version {
    type Error = anyhow::Error;
    fn try_from(raw: String) -> Result<Self> {
        raw.parse()
    }
}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Channel {
    /// The version `claude` is without envai.
    Usual,
    Stable,
    Latest,
    Pinned(Version),
}

impl FromStr for Channel {
    type Err = anyhow::Error;

    fn from_str(raw: &str) -> Result<Self> {
        match raw {
            "usual" => Ok(Self::Usual),
            "stable" => Ok(Self::Stable),
            "latest" => Ok(Self::Latest),
            other => other
                .parse()
                .map(Self::Pinned)
                .map_err(|_| anyhow!("expected usual, stable, latest or a version, got '{other}'")),
        }
    }
}

impl TryFrom<String> for Channel {
    type Error = anyhow::Error;
    fn try_from(raw: String) -> Result<Self> {
        raw.parse()
    }
}

impl From<Channel> for String {
    fn from(channel: Channel) -> Self {
        channel.to_string()
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usual => f.write_str("usual"),
            Self::Stable => f.write_str("stable"),
            Self::Latest => f.write_str("latest"),
            Self::Pinned(version) => version.fmt(f),
        }
    }
}

impl Channel {
    /// The version to install. Where there is no usual Claude to take it
    /// from, it is the newest stable one.
    pub fn version(&self, usual: Option<Version>, releases: &dyn ReleaseSource) -> Result<Version> {
        match self {
            Self::Usual => usual.map_or_else(|| releases.newest(Line::Stable), Ok),
            Self::Stable => releases.newest(Line::Stable),
            Self::Latest => releases.newest(Line::Latest),
            Self::Pinned(version) => Ok(version.clone()),
        }
    }
}

/// What Anthropic publishes a newest version of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Stable,
    Latest,
}

impl Line {
    pub fn path(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Latest => "latest",
        }
    }
}

/// What the release manifest promises about one binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub sha256: String,
    pub size: u64,
}

/// Where Claude Code comes from.
pub trait ReleaseSource {
    fn newest(&self, line: Line) -> Result<Version>;
    fn artifact(&self, version: &Version) -> Result<Artifact>;
    fn open(&self, version: &Version) -> Result<Box<dyn Read>>;
}

const RELEASES: &str = "https://downloads.claude.ai/claude-code-releases";
const SMALL_BODY: u64 = 1024 * 1024;

/// The address the official installer downloads from.
pub struct OfficialReleases {
    agent: ureq::Agent,
}

impl Default for OfficialReleases {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .user_agent("envai")
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl OfficialReleases {
    fn text(&self, path: &str) -> Result<String> {
        let address = format!("{RELEASES}/{path}");
        let mut response = self
            .agent
            .get(&address)
            .call()
            .with_context(|| format!("cannot reach {address}"))?;
        Ok(response
            .body_mut()
            .with_config()
            .limit(SMALL_BODY)
            .read_to_string()?)
    }
}

impl ReleaseSource for OfficialReleases {
    fn newest(&self, line: Line) -> Result<Version> {
        self.text(line.path())?.trim().parse()
    }

    fn artifact(&self, version: &Version) -> Result<Artifact> {
        parse_manifest(
            &self.text(&format!("{version}/manifest.json"))?,
            platform()?,
        )
    }

    fn open(&self, version: &Version) -> Result<Box<dyn Read>> {
        let address = format!("{RELEASES}/{version}/{}/claude", platform()?);
        let response = self
            .agent
            .get(&address)
            .call()
            .with_context(|| format!("cannot download {address}"))?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

pub fn parse_manifest(json: &str, platform: &str) -> Result<Artifact> {
    let manifest: Value =
        serde_json::from_str(json).context("the release manifest is not readable")?;
    let entry = &manifest["platforms"][platform];
    let sha256 = entry["checksum"].as_str().unwrap_or_default();
    if sha256.len() != 64 || !sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        bail!("the release manifest has no checksum for {platform}")
    }
    let size = entry["size"]
        .as_u64()
        .context("the release manifest has no size")?;
    Ok(Artifact {
        sha256: sha256.into(),
        size,
    })
}

fn platform() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("darwin-arm64"),
        ("macos", "x86_64") => Ok("darwin-x64"),
        (os, arch) => bail!("envai runs on macOS, not on {os} {arch}"),
    }
}
