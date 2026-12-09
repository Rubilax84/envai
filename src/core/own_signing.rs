//! What vouches for an envai release besides its checksum: the maintainer's
//! signature over each checksum file, by a key kept in envai itself. A
//! checksum fetched from the same place as the program vouches only that the
//! download was not cut short; the signature says who published it.

use anyhow::{Context, Result};

use super::release::Version;
use super::release_key::ReleaseKey;

/// The first envai release signed by its maintainer.
const FIRST_SIGNED: &str = "0.17.0";

/// envai's releases from `first` on, signed by `key`.
#[derive(Debug, Clone)]
pub struct OwnSigning {
    pub key: ReleaseKey,
    pub first: Version,
}

impl OwnSigning {
    /// The key envai's own releases are signed with, from the release that
    /// first shipped it (RELEASING.md, "The signing key"). Older releases are
    /// checked against their checksum alone.
    pub fn envai() -> Option<Self> {
        Some(Self {
            key: ReleaseKey::envai(),
            first: FIRST_SIGNED.parse().expect("FIRST_SIGNED is a version"),
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A checksum file signed by `gpg` with the maintainer's key, as
    /// `scripts/sign-release.sh` signs one.
    const CHECKSUMS: &str = include_str!("../../tests/fixtures/own-signing/envai-macos.sha256");
    const SIGNATURE: &str = include_str!("../../tests/fixtures/own-signing/envai-macos.sha256.asc");

    fn signing() -> OwnSigning {
        OwnSigning::envai().expect("envai pins its key")
    }

    fn version(text: &str) -> Version {
        text.parse().expect("a version")
    }

    #[test]
    fn a_gpg_signature_by_the_pinned_key_is_believed() {
        let signed = signing().vouch(&version(FIRST_SIGNED), CHECKSUMS, || {
            Ok(Some(SIGNATURE.to_owned()))
        });
        assert!(signed.is_ok(), "{signed:?}");
    }

    #[test]
    fn a_checksum_file_changed_after_signing_is_refused() {
        let changed = CHECKSUMS.replacen('0', "1", 1);
        let refused = signing().vouch(&version(FIRST_SIGNED), &changed, || {
            Ok(Some(SIGNATURE.to_owned()))
        });
        let message = format!("{:#}", refused.expect_err("refused"));
        assert!(
            message.contains("not signed by its maintainer"),
            "{message}"
        );
    }

    #[test]
    fn a_signed_release_without_its_signature_is_refused() {
        let refused = signing().vouch(&version("0.17.1"), CHECKSUMS, || Ok(None));
        let message = format!("{:#}", refused.expect_err("refused"));
        assert!(message.contains("has no signature"), "{message}");
    }

    #[test]
    fn a_release_before_signing_began_is_left_to_its_checksum() {
        let left = signing().vouch(&version("0.16.0"), "anything", || {
            panic!("no signature is fetched for an older release")
        });
        assert!(left.is_ok(), "{left:?}");
    }
}
