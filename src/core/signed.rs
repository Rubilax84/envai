//! What Claude Code's release manifest promises, believed only once
//! Anthropic's signature over it holds: every checksum envai checks a
//! download against comes from it.

use std::io::Read;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::os::Os;
use super::platform::Platform;
use super::release::{Artifact, ReleaseSource, Version, parse_manifest};
use super::release_key::ReleaseKey;

/// The first version whose manifest Anthropic signed.
pub const FIRST_SIGNED: &str = "2.1.89";

/// What vouches for a version's build before it is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// Anthropic's signature over the manifest.
    SignedManifest,
    /// The signature macOS checks on the binary itself, the manifest of
    /// such a version being signed by nobody.
    SignedBinary,
    /// Nothing does: neither its manifest nor, on Linux, its binary is
    /// signed.
    Nothing,
}

/// A signed manifest wherever there is one; before there was, a Mac still
/// has the signature of the binary, and Linux has nothing.
pub fn proof(os: Os, version: &Version) -> Proof {
    let first: Version = FIRST_SIGNED.parse().expect("a version");
    match (version >= &first, os) {
        (true, _) => Proof::SignedManifest,
        (false, Os::Mac) => Proof::SignedBinary,
        (false, Os::Linux) => Proof::Nothing,
    }
}

/// Claude Code's releases for one platform, checked against one key.
pub struct SignedReleases<'a> {
    pub source: &'a dyn ReleaseSource,
    pub key: ReleaseKey,
    pub platform: Platform,
}

impl SignedReleases<'_> {
    /// What the manifest promises of this platform's build, once it is
    /// known to be Anthropic's. A version nothing vouches for is refused
    /// before anything is downloaded.
    pub fn artifact(&self, version: &Version) -> Result<Artifact> {
        let proof = proof(self.platform.os(), version);
        if proof == Proof::Nothing {
            bail!(
                "Claude {version} cannot be installed on Linux: its builds are not signed, and \
                 neither is its manifest before {FIRST_SIGNED}. Choose {FIRST_SIGNED} or newer"
            )
        }
        let manifest = self.source.manifest(version)?;
        if proof == Proof::SignedManifest {
            self.check(version, &manifest)?;
            of_version(version, &manifest)?;
        }
        parse_manifest(&manifest, self.platform.name())
    }

    pub fn open(&self, version: &Version) -> Result<Box<dyn Read>> {
        self.source.open(version, self.platform)
    }

    fn check(&self, version: &Version, manifest: &str) -> Result<()> {
        let Some(signature) = self.source.manifest_signature(version)? else {
            bail!(
                "Claude {version} has no signature on its manifest, so nothing in it can be \
                 trusted; it was not installed"
            )
        };
        self.key
            .verify(manifest.as_bytes(), &signature)
            .with_context(|| {
                format!("the manifest of Claude {version} is not signed by Anthropic; it was not installed")
            })
    }
}

/// A signature says who wrote a manifest, not which version it was asked
/// for: an older one, signed as truly, could be served in a newer one's
/// place, and its build installed under the newer number. The manifest
/// names its own version, and that must be the one asked for.
fn of_version(version: &Version, manifest: &str) -> Result<()> {
    let said: Value =
        serde_json::from_str(manifest).context("the release manifest is not readable")?;
    let named = said["version"]
        .as_str()
        .and_then(|named| named.parse::<Version>().ok());
    match named {
        Some(named) if named == *version => Ok(()),
        Some(named) => {
            bail!("the signed manifest is of Claude {named}, not {version}; it was not installed")
        }
        None => bail!(
            "the signed manifest of Claude {version} does not say its version; it was not installed"
        ),
    }
}
