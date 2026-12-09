//! What a value under a secret's name is: a secret, or code, a literal, a
//! path or a placeholder that only says where the secret comes from.
//!
//! Some values are never a secret, however they are written (`is_kept`):
//! `true`, `false`, `null` and the like (`"has_password":true`), and a
//! path to a file (`ssh_key: ~/.ssh/id_rsa.pub`,
//! `GOOGLE_APPLICATION_CREDENTIALS=/path/to/sa.json`): one whose parts
//! hold nothing but letters, digits, `.`, `_` and `-`, which no base64
//! secret does, and that starts at the home, the current or the parent
//! folder, or at the root with an extension on its last part.
//!
//! A placeholder stands for a secret and names it (`is_placeholder`):
//! `<token>`, `<your-password>`, `%PASSWORD%`, `********`; what brackets
//! hold that names nothing may be the secret itself (`<Winter2024>`).

use super::names::names_secret;
use super::source::is_placeholder_word;

/// Values that are never a secret, in any case.
const LITERALS: &[&str] = &["true", "false", "null", "none", "nil", "undefined"];

/// How a placeholder opens, and how it closes.
const PLACEHOLDERS: &[(&str, &str)] = &[("<", ">"), ("%", "%")];

/// Where a relative path starts.
const RELATIVE_STARTS: &[&str] = &["~/", "./", "../"];

/// Whether a value is never a secret, however it is written.
pub(super) fn is_kept(value: &str) -> bool {
    LITERALS.iter().any(|word| value.eq_ignore_ascii_case(word)) || is_file_path(value)
}

/// A value that only stands for one (see the module's text).
pub(super) fn is_placeholder(content: &str) -> bool {
    let stars = !content.is_empty() && content.bytes().all(|b| b == b'*');
    stars
        || PLACEHOLDERS.iter().any(|(open, close)| {
            let inside = content
                .strip_prefix(open)
                .and_then(|rest| rest.strip_suffix(close))
                .filter(|inside| !inside.is_empty());
            inside.is_some_and(names_one)
        })
}

/// What a placeholder holds: a secret's name, or a sample's words for one.
fn names_one(inside: &str) -> bool {
    let inside = inside.trim();
    names_secret(inside)
        || is_placeholder_word(inside)
        || inside.split([' ', '-', '_']).any(names_secret)
}

/// Plain parts from the home, the current or the parent folder, or from
/// the root with an extension at its end (see the module's text).
fn is_file_path(value: &str) -> bool {
    let plain = |rest: &str| {
        rest.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
    };
    if let Some(from) = RELATIVE_STARTS
        .iter()
        .find(|from| value.starts_with(**from))
    {
        return plain(&value[from.len()..]);
    }
    let Some(rest) = value.strip_prefix('/') else {
        return false;
    };
    let last = rest.rsplit('/').next().unwrap_or_default();
    let extension = last.rsplit_once('.').map(|(_, ext)| ext);
    plain(rest)
        && extension
            .is_some_and(|ext| !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
}
