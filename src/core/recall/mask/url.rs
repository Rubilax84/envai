//! What a URL carries: the password of `scheme://user:password@host`,
//! which keeps the user and the host (a password that is a shell
//! reference, `oauth2:$GITLAB_TOKEN@`, is kept too), a key standing for
//! the user (`https://<32 hex>@o1.ingest.sentry.io`), the path of a
//! webhook, which is its secret (`hooks.slack.com/services/T…/B…/…`), and a
//! Telegram bot's token in its path (`/bot123456:<token>/sendMessage`).

use super::reference::stands_for_value;
use super::{Found, MASKED, is_token_char, is_word_boundary, last_char, scan_while};

const SCHEME_END: &str = "://";

/// Where a webhook's secret path starts: everything after it is masked.
const WEBHOOK_PREFIXES: &[&str] = &[
    "hooks.slack.com/services/",
    "discord.com/api/webhooks/",
    "discordapp.com/api/webhooks/",
];

/// A user that is a key: letters and digits, both, this long at least.
const KEY_USER_MIN: usize = 20;

/// `bot<id>:<token>` in a Telegram API path.
const BOT: &str = "bot";
const BOT_ID_MIN: usize = 5;
const BOT_TOKEN_MIN: usize = 30;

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
    let Some((user, password)) = userinfo.split_once(':') else {
        return is_key(userinfo).then(|| (format!("{SCHEME_END}{MASKED}@"), at + 1));
    };
    let password_start = start + user.len() + 1;
    if password.is_empty() {
        return None;
    }
    if password == MASKED || stands_for_value(text, password_start, at) {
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

/// `/bot<id>:<token>`, the token masked.
pub(super) fn try_bot_token(text: &str, i: usize, before: &str) -> Found {
    if last_char(before) != Some('/') || !text[i..].starts_with(BOT) {
        return None;
    }
    let id_start = i + BOT.len();
    let id_end = scan_while(text, id_start, |b| b.is_ascii_digit());
    if id_end - id_start < BOT_ID_MIN || text.as_bytes().get(id_end) != Some(&b':') {
        return None;
    }
    let token_end = scan_while(text, id_end + 1, is_token_char);
    (token_end - id_end > BOT_TOKEN_MIN)
        .then(|| (format!("{}{MASKED}", &text[i..=id_end]), token_end))
}

/// Letters and digits, both, at least `KEY_USER_MIN` of them.
fn is_key(user: &str) -> bool {
    let bytes = user.as_bytes();
    bytes.len() >= KEY_USER_MIN
        && bytes.iter().all(u8::is_ascii_alphanumeric)
        && bytes.iter().any(u8::is_ascii_digit)
        && bytes.iter().any(u8::is_ascii_alphabetic)
}

/// The authority ends at the path, the query, the fragment, or where the
/// URL itself ends (a space, a quote, an escaped quote).
fn is_authority_char(b: u8) -> bool {
    !b.is_ascii_whitespace()
        && !matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b'\\' | b'<' | b'>')
}
