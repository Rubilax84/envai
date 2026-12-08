//! A value whose key names a secret: `DB_PASSWORD=x`, `password = "x"`,
//! `"api_key": "x"`, `X-Api-Key: x`, `token := x`, and the same inside a
//! JSON-encoded string, where every quote is written `\"`.
//!
//! The key is judged by its last word. `password`, `secret`, `token` and
//! the like end a secret's name however it is joined (`dbpassword`,
//! `authToken`); `key`, `auth`, `pwd` and `pass` only after `_`, `-` or a
//! capital (`api_key`, `X-Api-Key`, `apiKey`, `DB_PASS`), since alone they
//! are ordinary (`key: value` in prose, the shell's `PWD`, `bypass`). A
//! name that only starts with one stays (`password_field`, `token_count =
//! 3`): it names something about the secret, not the secret.
//!
//! Written `KEY=value`, the environment's way, any value is masked. With a
//! blank on either side of the separator, the way code assigns and types
//! (`let token = lexer.next();`), a quoted value is, and an unquoted one
//! only when it looks like a secret (`shape`).

use super::quote::{Quote, mask_quoted};
use super::shape::looks_like_secret;
use super::{Found, MASKED, is_word_boundary, masked_at, scan_name, scan_while, skip_blanks};

/// End a secret's name however they are joined to what comes before.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "credential",
    "credentials",
    "apikey",
    "accesskey",
    "privatekey",
];

/// End a secret's name only as a word of their own.
const COMPOUND_WORDS: &[&str] = &["key", "auth", "pwd", "pass"];

pub(super) fn try_key_value(text: &str, i: usize, prev: Option<char>) -> Found {
    if !is_word_boundary(prev) {
        return None;
    }
    let bytes = text.as_bytes();
    let quote = Quote::at(bytes, i);
    let name_start = i + quote.map_or(0, Quote::len);
    let name_end = scan_name(text, name_start)?;
    if !names_secret(&text[name_start..name_end]) {
        return None;
    }
    let mut pos = name_end;
    if let Some(q) = quote {
        if !q.closes_at(bytes, pos) {
            return None;
        }
        pos += q.len();
    }
    let (pos, spaced) = separator_end(bytes, pos)?;
    let prefix = &text[i..pos];
    if Quote::at(bytes, pos).is_some() {
        return mask_quoted(text, pos, prefix);
    }
    let val_end = scan_while(text, pos, is_unquoted_value_char);
    let value = &text[pos..val_end];
    if value.is_empty() || masked_at(text, pos) || (spaced && !looks_like_secret(value)) {
        return None;
    }
    Some((format!("{prefix}{MASKED}"), val_end))
}

/// Past `=`, `:` or `:=`, and whether a blank stands on either side of it;
/// `==`, `=>` and `::` are code, not an assignment, and a line's end leaves
/// nothing to mask.
fn separator_end(bytes: &[u8], name_end: usize) -> Option<(usize, bool)> {
    let mut pos = skip_blanks(bytes, name_end);
    let blank_before = pos > name_end;
    let sep = *bytes.get(pos)?;
    if sep != b'=' && sep != b':' {
        return None;
    }
    pos += 1;
    match (sep, bytes.get(pos)) {
        (b':', Some(b'=')) => pos += 1,
        (_, Some(b'=' | b'>' | b':')) => return None,
        _ => {}
    }
    let value_start = skip_blanks(bytes, pos);
    let first = *bytes.get(value_start)?;
    let spaced = blank_before || value_start > pos;
    (first != b'\n' && first != b'\r').then_some((value_start, spaced))
}

/// Whether a key's last word says its value is a secret.
pub(super) fn names_secret(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if SECRET_WORDS.iter().any(|word| lower.ends_with(word)) {
        return true;
    }
    COMPOUND_WORDS.iter().any(|word| {
        let Some(at) = lower.len().checked_sub(word.len()).filter(|&at| at > 0) else {
            return false;
        };
        let bytes = name.as_bytes();
        let joined = matches!(bytes[at - 1], b'_' | b'-');
        let hump = bytes[at].is_ascii_uppercase() && !bytes[at - 1].is_ascii_uppercase();
        lower.ends_with(word) && (joined || hump)
    })
}

pub(super) fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}
