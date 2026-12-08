//! Secrets recognised by their own shape, wherever they stand: a provider's
//! token prefix (`ya29.` for a Google OAuth access token), an AWS access key
//! id, a JWT, and the value after `Bearer`.

use super::{Found, MASKED, MIN_TOKEN_LEN, is_token_char, is_word_boundary, last_char, scan_while};

const BEARER: &str = "bearer ";

/// Order matters: `sk-ant-` must be checked before `sk-`.
const TOKEN_PREFIXES: &[&str] = &[
    "sk-ant-",
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "rk_test_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "AIza",
    "ya29.",
];

/// Prefixes that also start ordinary identifiers (`hf_hub_download`,
/// `npm_config_cache`): their tokens are letters and digits only, with at
/// least one digit, and end there.
const PLAIN_PREFIXES: &[&str] = &["hf_", "npm_"];

/// AWS access key ids: long-lived (`AKIA`) and temporary (`ASIA`).
const AWS_PREFIXES: &[&str] = &["AKIA", "ASIA"];

/// What every JWT part but the signature starts with: base64 of `{"`.
const JWT_HEAD: &str = "eyJ";
const JWT_PART_MIN: usize = 10;

/// `Bearer <token>` in any case; the word is kept as written. A value that
/// already holds a mask is passed over as it is: a shorter one around a
/// secret masked by another matcher grows past `MIN_TOKEN_LEN` once
/// masked, and would be masked again on a second pass.
pub(super) fn try_bearer(text: &str, i: usize, before: &str) -> Found {
    let word = text.get(i..i + BEARER.len())?;
    if !is_word_boundary(before) || !word.eq_ignore_ascii_case(BEARER) {
        return None;
    }
    let val_start = i + BEARER.len();
    let val_end = scan_while(text, val_start, |b| {
        !b.is_ascii_whitespace() && b != b'"' && b != b'\'' && b != b'\\'
    });
    if text[val_start..val_end].contains(MASKED) {
        return Some((text[i..val_end].to_owned(), val_end));
    }
    if val_end - val_start < MIN_TOKEN_LEN {
        return None;
    }
    Some((format!("{word}{MASKED}"), val_end))
}

pub(super) fn try_prefix_token(text: &str, i: usize, before: &str) -> Found {
    if !is_word_boundary(before) {
        return None;
    }
    let rest = &text[i..];
    if AWS_PREFIXES.iter().any(|prefix| rest.starts_with(prefix)) {
        let body_start = i + 4;
        let body_end = scan_while(text, body_start, |b| {
            b.is_ascii_uppercase() || b.is_ascii_digit()
        });
        return (body_end - body_start >= MIN_TOKEN_LEN).then(|| (MASKED.to_owned(), body_end));
    }
    if let Some(prefix) = PLAIN_PREFIXES.iter().find(|p| rest.starts_with(**p)) {
        return plain_token(text, i + prefix.len());
    }
    let prefix = TOKEN_PREFIXES.iter().find(|p| rest.starts_with(**p))?;
    let body_start = i + prefix.len();
    let body_end = scan_while(text, body_start, is_token_char);
    (body_end - body_start >= MIN_TOKEN_LEN).then(|| (MASKED.to_owned(), body_end))
}

fn plain_token(text: &str, body_start: usize) -> Found {
    let body_end = scan_while(text, body_start, |b| b.is_ascii_alphanumeric());
    let body = &text.as_bytes()[body_start..body_end];
    let ends_clean = text
        .as_bytes()
        .get(body_end)
        .is_none_or(|&b| !is_token_char(b));
    let shaped = body.len() >= MIN_TOKEN_LEN && body.iter().any(u8::is_ascii_digit);
    (shaped && ends_clean).then(|| (MASKED.to_owned(), body_end))
}

/// `eyJ<header>.eyJ<payload>.<signature>`, all three parts masked. A JWT
/// starts a run of its own characters: one inside a run (`x-eyJ…`) is not
/// a token, and trying each would scan the run again from every `-`.
pub(super) fn try_jwt(text: &str, i: usize, before: &str) -> Found {
    if last_char(before).is_some_and(|c| u8::try_from(c).is_ok_and(is_token_char)) {
        return None;
    }
    let header_end = jwt_part(text, i)?;
    let payload_end = jwt_part(text, header_end + 1)?;
    let signature_start = payload_end + 1;
    let signature_end = scan_while(text, signature_start, is_token_char);
    (signature_end > signature_start).then(|| (MASKED.to_owned(), signature_end))
}

/// The end of a part that starts `eyJ` at `start`, when a `.` follows it.
fn jwt_part(text: &str, start: usize) -> Option<usize> {
    if !text.get(start..)?.starts_with(JWT_HEAD) {
        return None;
    }
    let end = scan_while(text, start, is_token_char);
    let long_enough = end - start >= JWT_PART_MIN;
    (long_enough && text.as_bytes().get(end) == Some(&b'.')).then_some(end)
}
