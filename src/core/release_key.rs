//! The key Anthropic signs Claude Code's release manifests with. It is kept
//! in envai itself: a key fetched beside the manifest would vouch for
//! nothing, and the fingerprint pinned here stops a key swapped in its file.

use std::borrow::Cow;

use anyhow::{Context, Result, bail};
use pgp::composed::{Deserializable, DetachedSignature, SignedPublicKey};
use pgp::types::KeyDetails;

/// From `https://downloads.claude.ai/keys/claude-code.asc`.
const ANTHROPIC_KEY: &str = include_str!("../../keys/claude-code.asc");
/// "Anthropic Claude Code Release Signing", as Anthropic publishes it.
pub const ANTHROPIC_FINGERPRINT: &str = "31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE";
/// The key envai's own releases are signed with (RELEASING.md, "The signing key").
const ENVAI_KEY: &str = include_str!("../../keys/envai-release.asc");
/// "envai release signing", made by envai's maintainer.
pub const ENVAI_FINGERPRINT: &str = "4ACE37AD7E65A92DEF66A2EA8D88C0463A57C9A9";

/// A public key, believed only with the fingerprint it was pinned to. It is
/// read when a signature is checked, not before: most of what envai does
/// never needs it.
#[derive(Debug, Clone)]
pub struct ReleaseKey {
    armored: Cow<'static, str>,
    fingerprint: Cow<'static, str>,
}

impl ReleaseKey {
    /// Anthropic's: the only key envai installs Claude Code with.
    pub const fn anthropic() -> Self {
        Self {
            armored: Cow::Borrowed(ANTHROPIC_KEY),
            fingerprint: Cow::Borrowed(ANTHROPIC_FINGERPRINT),
        }
    }

    /// envai's maintainer's: the only key envai upgrades itself with.
    pub const fn envai() -> Self {
        Self {
            armored: Cow::Borrowed(ENVAI_KEY),
            fingerprint: Cow::Borrowed(ENVAI_FINGERPRINT),
        }
    }

    /// Another key, for tests that sign with one of their own: whatever
    /// installs a real Claude takes `anthropic()`.
    pub fn pinned(armored: String, fingerprint: String) -> Self {
        Self {
            armored: Cow::Owned(armored),
            fingerprint: Cow::Owned(fingerprint),
        }
    }

    /// Whether `signature`, armored and detached, is this key's over
    /// `signed`, byte for byte.
    pub fn verify(&self, signed: &[u8], signature: &str) -> Result<()> {
        let key = self.read()?;
        let (signature, _) =
            DetachedSignature::from_string(signature).context("the signature is not readable")?;
        signature
            .verify(&key.primary_key, signed)
            .context("the signature does not match")
    }

    fn read(&self) -> Result<SignedPublicKey> {
        let (key, _) = SignedPublicKey::from_string(&self.armored)
            .context("the signing key is not readable")?;
        let found = hex::encode_upper(key.fingerprint().as_bytes());
        if !found.eq_ignore_ascii_case(&self.fingerprint) {
            bail!(
                "the signing key is {found}, not the one envai trusts, {}",
                self.fingerprint
            )
        }
        Ok(key)
    }
}
