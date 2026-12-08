//! What a URL carries: the password of `scheme://user:password@host`,
//! which keeps the user and the host, and the path of a webhook, which is
//! its secret (`hooks.slack.com/services/T…/B…/…`).

use super::{Found, MASKED, is_word_boundary, last_char, scan_while};

const SCHEME_END: &str = "://";

/// Where a webhook's secret path starts: everything after it is masked.
const WEBHOOK_PREFIXES: &[&str] = &["hooks.slack.com/services/"];

pub(super) fn try_userinfo(text: &str, i: usize, before: &str) -> Found {
    if !last_char(before).is_some_and(|c| c.is_ascii_alphanumeric())
        || !text[i..].starts_with(SCHEME_END)
    {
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
    if password.is_empty() {
        return None;
    }
    if password == MASKED {
        return Some((text[i..=at].to_owned(), at + 1));
    }
    Some((format!("{SCHEME_END}{user}:{MASKED}@"), at + 1))
}

/// `hooks.slack.com/services/<path>`, the path masked.
pub(super) fn try_webhook(text: &str, i: usize, before: &str) -> Found {
    if !is_word_boundary(before) {
        return None;
    }
    let prefix = WEBHOOK_PREFIXES
        .iter()
        .find(|p| text[i..].starts_with(**p))?;
    let start = i + prefix.len();
    let end = scan_while(text, start, |b| {
        b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-')
    });
    (end > start).then(|| (format!("{prefix}{MASKED}"), end))
}

/// The authority ends at the path, the query, the fragment, or where the
/// URL itself ends (a space, a quote, an escaped quote).
fn is_authority_char(b: u8) -> bool {
    !b.is_ascii_whitespace()
        && !matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b'\\' | b'<' | b'>')
}
