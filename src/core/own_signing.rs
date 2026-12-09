//! What vouches for an envai release besides its checksum: the maintainer's
//! signature over each checksum file, by a key kept in envai itself. A
//! checksum fetched from the same place as the program vouches only that the
//! download was not cut short; the signature says who published it.

use anyhow::{Context, Result};

use super::release::Version;
use super::release_key::ReleaseKey;

/// envai's releases from `first` on, signed by `key`.
#[derive(Debug, Clone)]
pub struct OwnSigning {
    pub key: ReleaseKey,
    pub first: Version,
}

impl OwnSigning {
    /// The key envai's own releases are signed with. None until its
    /// maintainer made one (RELEASING.md, "The signing key"): until then a
    /// release is checked against its checksum alone, as before.
    pub fn envai() -> Option<Self> {
        None
    }

    /// Believes `checksums`, the checksum file of `version`, only with this
    /// key's signature over it, from the first signed release on; the
    /// signature is fetched only then. A release made before signing began is
    /// left to its checksum.
    pub fn vouch(
        &self,
        version: &Version,
        checksums: &str,
        signature: impl FnOnce() -> Result<Option<String>>,
    ) -> Result<()> {
        if *version < self.first {
            return Ok(());
        }
        let signature = signature()?.with_context(|| {
            format!("envai {version} has no signature on its checksum; nothing was installed")
        })?;
        self.key
            .verify(checksums.as_bytes(), &signature)
            .with_context(|| {
                format!("envai {version} is not signed by its maintainer; nothing was installed")
            })
    }
}
