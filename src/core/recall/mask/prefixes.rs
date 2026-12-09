//! Providers' token prefixes, each with the shape of what follows it: the
//! characters a token's body is made of and how long it is at least, so a
//! word that only starts like one (`xai-sdk`, `dapi_client`, `key-value`)
//! is not taken for a token.

/// What a token's body is made of.
#[derive(Clone, Copy)]
pub(super) enum Body {
    /// Letters, digits, `_` and `-`, to the end of the run.
    Token,
    /// The same and `.`, for tokens of parts (`SG.<id>.<secret>`).
    Dotted,
    /// Letters and digits, ending there.
    Alnum,
    /// Hexadecimal digits, ending there.
    Hex,
    /// Capitals and digits, ending there (`AGE-SECRET-KEY-1…`).
    UpperDigits,
}

impl Body {
    pub(super) fn holds(self, b: u8) -> bool {
        match self {
            Self::Token => b.is_ascii_alphanumeric() || b == b'_' || b == b'-',
            Self::Dotted => b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'),
            Self::Alnum => b.is_ascii_alphanumeric(),
            Self::Hex => b.is_ascii_hexdigit(),
            Self::UpperDigits => b.is_ascii_uppercase() || b.is_ascii_digit(),
        }
    }

    /// Whether a body of this kind must end where a run of token
    /// characters ends: one that does not is part of a longer word.
    pub(super) fn ends_clean(self) -> bool {
        !matches!(self, Self::Token | Self::Dotted)
    }
}

/// A prefix, the least length of the body after it, and its shape.
pub(super) type Prefix = (&'static str, usize, Body);

/// Shortest body of the prefixes that need no more.
const ANY: usize = 16;

/// Tried in order, the first that starts the text decides: `sk-ant-`
/// before `sk-`.
pub(super) const PREFIXES: &[Prefix] = &[
    ("sk-ant-", ANY, Body::Token),
    ("sk-", ANY, Body::Token),
    ("sk_live_", ANY, Body::Token),
    ("sk_test_", ANY, Body::Token),
    ("rk_live_", ANY, Body::Token),
    ("rk_test_", ANY, Body::Token),
    ("whsec_", 24, Body::Token),
    ("ghp_", ANY, Body::Token),
    ("gho_", ANY, Body::Token),
    ("ghu_", ANY, Body::Token),
    ("ghs_", ANY, Body::Token),
    ("ghr_", ANY, Body::Token),
    ("github_pat_", ANY, Body::Token),
    ("glpat-", ANY, Body::Token),
    ("glptt-", 20, Body::Token),
    ("gldt-", 20, Body::Token),
    ("glrt-", 20, Body::Token),
    ("xoxa-", ANY, Body::Token),
    ("xoxb-", ANY, Body::Token),
    ("xoxp-", ANY, Body::Token),
    ("xoxe.", 24, Body::Token),
    ("xoxe-", 24, Body::Token),
    ("xapp-", 24, Body::Token),
    ("AIza", ANY, Body::Token),
    ("ya29.", ANY, Body::Token),
    ("GOCSPX-", 24, Body::Token),
    ("SG.", 60, Body::Dotted),
    ("dop_v1_", 64, Body::Hex),
    ("pypi-", 50, Body::Token),
    ("shpat_", 32, Body::Hex),
    ("shpss_", 32, Body::Hex),
    ("shpca_", 32, Body::Hex),
    ("lin_api_", 32, Body::Alnum),
    ("hvs.", 24, Body::Token),
    ("hvb.", 24, Body::Token),
    ("AGE-SECRET-KEY-1", 50, Body::UpperDigits),
    ("ntn_", 40, Body::Alnum),
    ("secret_", 40, Body::Alnum),
    ("gsk_", 40, Body::Alnum),
    ("xai-", 40, Body::Alnum),
    ("tskey-", 20, Body::Token),
    ("dapi", 32, Body::Hex),
    ("figd_", 30, Body::Token),
    ("r8_", 30, Body::Alnum),
    ("ATATT", 60, Body::Token),
    ("vercel_", 24, Body::Alnum),
    ("dp.st.", 30, Body::Token),
    ("dp.pt.", 30, Body::Token),
    ("pul-", 40, Body::Hex),
    ("fm2_", 40, Body::Token),
    ("key-", 32, Body::Hex),
    ("SK", 32, Body::Hex),
    ("v1.0-", 100, Body::Token),
    ("dckr_pat_", 20, Body::Token),
    ("dckr_oat_", 20, Body::Token),
    ("glsa_", 40, Body::Token),
    ("glc_", 32, Body::Token),
    ("glcbt-", 20, Body::Token),
    ("glft-", 20, Body::Token),
    ("glagent-", 20, Body::Token),
    ("sntrys_", 40, Body::Token),
    ("sntryu_", 64, Body::Hex),
    ("PMAK-", 50, Body::Token),
    ("rubygems_", 48, Body::Hex),
    ("pscale_tkn_", 32, Body::Token),
    ("pscale_pw_", 32, Body::Token),
    ("doo_v1_", 64, Body::Hex),
    ("dor_v1_", 64, Body::Hex),
    ("shppa_", 32, Body::Hex),
    ("NRAK-", 27, Body::UpperDigits),
    ("phx_", 40, Body::Alnum),
    ("pplx-", 40, Body::Alnum),
    ("nvapi-", 40, Body::Token),
    ("tvly-", 24, Body::Token),
    ("sbp_", 40, Body::Hex),
    ("sb_secret_", 24, Body::Token),
];
