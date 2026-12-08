use std::fmt;
use std::io::Read;
use std::str::FromStr;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::net;
use super::platform::Platform;

/// A version that is safe to put into a path or an address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Version(String);

impl Version {
    /// The one of the program that is running.
    pub fn of_envai() -> Self {
        Self(env!("CARGO_PKG_VERSION").into())
    }

    fn numbers(&self) -> Vec<u64> {
        let numbers = self.0.split('-').next().unwrap_or_default();
        numbers
            .split('.')
            .map(|part| part.parse().unwrap_or(u64::MAX))
            .collect()
    }

    /// What follows the numbers, `rc1` in `0.16.0-rc1`.
    fn pre_release(&self) -> Option<&str> {
        self.0.split_once('-').map(|(_, suffix)| suffix)
    }
}

/// 2.1.99 comes before 2.1.100, and 0.16.0-rc1 before 0.16.0.
impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let rank = |v: &Self| {
            (
                v.numbers(),
                v.pre_release().is_none(),
                v.pre_release().map(str::to_owned),
            )
        };
        rank(self).cmp(&rank(other))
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

/// Where Claude Code comes from. It hands over what is published as it is:
/// believing it is `SignedReleases`'s to decide.
pub trait ReleaseSource {
    fn newest(&self, line: Line) -> Result<Version>;
    /// The version's manifest, the checksums of every build.
    fn manifest(&self, version: &Version) -> Result<String>;
    /// Its detached signature, armored; `None` where none is published.
    fn manifest_signature(&self, version: &Version) -> Result<Option<String>>;
    fn open(&self, version: &Version, platform: Platform) -> Result<Box<dyn Read>>;
}

const RELEASES: &str = "https://downloads.claude.ai/claude-code-releases";
const MANIFEST: &str = "manifest.json";

/// The address the official installer downloads from.
pub struct OfficialReleases {
    agent: ureq::Agent,
}

impl Default for OfficialReleases {
    fn default() -> Self {
        Self {
            agent: net::careful().build().into(),
        }
    }
}

impl OfficialReleases {
    fn text(&self, path: &str) -> Result<String> {
        net::text(&self.agent, &format!("{RELEASES}/{path}"))
    }
}

impl ReleaseSource for OfficialReleases {
    fn newest(&self, line: Line) -> Result<Version> {
        self.text(line.path())?.trim().parse()
    }

    fn manifest(&self, version: &Version) -> Result<String> {
        self.text(&format!("{version}/{MANIFEST}"))
    }

    fn manifest_signature(&self, version: &Version) -> Result<Option<String>> {
        let address = format!("{RELEASES}/{version}/{MANIFEST}.sig");
        net::text_if_there(&self.agent, &address)
    }

    fn open(&self, version: &Version, platform: Platform) -> Result<Box<dyn Read>> {
        let address = format!("{RELEASES}/{version}/{}/claude", platform.name());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pre_release_comes_before_its_release_and_after_the_one_before() {
        let v = |raw: &str| raw.parse::<Version>().unwrap();
        for (older, newer) in [
            ("2.1.99", "2.1.100"),
            ("0.16.0-rc1", "0.16.0"),
            ("0.16.0-rc1", "0.16.0-rc2"),
            ("0.15.2", "0.16.0-rc1"),
            ("0.16.0", "0.16.1-rc1"),
        ] {
            assert!(v(older) < v(newer), "{older} < {newer}");
        }
        assert_eq!(v("0.16.0").cmp(&v("0.16.0")), std::cmp::Ordering::Equal);
    }
}
