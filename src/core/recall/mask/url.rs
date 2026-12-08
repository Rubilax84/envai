//! The password of a URL: `scheme://user:password@host` keeps the user and
//! the host and loses the password.

use super::{Found, MASKED};

const SCHEME_END: &str = "://";

pub(super) fn try_userinfo(text: &str, i: usize, prev: Option<char>) -> Found {
    if !prev.is_some_and(|c| c.is_ascii_alphanumeric()) || !text[i..].starts_with(SCHEME_END) {
        return None;
    }
    let start = i + SCHEME_END.len();
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len() && is_authority_char(bytes[end]) {
        end += 1;
    }
    // The last `@`: a password may hold one written raw.
    let at = start + text[start..end].rfind('@')?;
    let userinfo = &text[start..at];
    let (user, password) = userinfo.split_once(':')?;
    if password.is_empty() || password == MASKED {
        return None;
    }
    Some((format!("{SCHEME_END}{user}:{MASKED}@"), at + 1))
}

/// The authority ends at the path, the query, the fragment, or where the
/// URL itself ends (a space, a quote, an escaped quote).
fn is_authority_char(b: u8) -> bool {
    !b.is_ascii_whitespace()
        && !matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b'\\' | b'<' | b'>')
}
