//! A value whose key names a secret: `DB_PASSWORD=x`, `password = "x"`,
//! `"api_key": "x"`, `X-Api-Key: x`, `token := x`, and the same inside a
//! JSON-encoded string, where every quote is written `\"`.
//!
//! Not every such name holds a secret: `key` after a word that a key is
//! named by (`TOKEN_KEY`, `sort_key`, `primaryKey`) is the name of a field,
//! and a TypeScript `type Token = ...` declares a type.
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
//! only when it looks like a secret (`shape`), and a quoted one unless it
//! reads as a sentence. A key inside a quoted string (`getpass("Password:
//! ")`) has no value: the quote after it closes that string.
//!
//! A shell reference (`${DB_PASSWORD:-}`) is kept (`reference`); a YAML
//! block scalar (`password: |`) masks the lines under it (`block`).

use super::quote::{Quote, mask_quoted, quoted_content};
use super::shape::{looks_like_prose, looks_like_secret};
use super::{
    Found, MASKED, block, is_word_boundary, keep_masked, reference, scan_name, scan_while,
    skip_blanks,
};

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

const KEY: &str = "key";

/// Before `key`, make it the name of a field: what a value is stored under
/// (`TOKEN_KEY`, `password_key`) or a key of a table (`sort_key`,
/// `primaryKey`), not a secret.
const FIELD_KEY_WORDS: &[&str] = &[
    "token",
    "password",
    "passwd",
    "passphrase",
    "credential",
    "credentials",
    "sort",
    "primary",
    "cache",
    "foreign",
    "partition",
];

/// `type` before a name declares a TypeScript type (`type Token = ...`).
const TYPE_KEYWORD: &[u8] = b"type";

/// How many blanks may stand between `type` and the name: the bound keeps
/// the look back constant.
const TYPE_BLANKS_MAX: usize = 8;

pub(super) fn try_key_value(text: &str, i: usize, before: &str) -> Found {
    if !is_word_boundary(before) {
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
    if declares_type(before) {
        return None;
    }
    match Quote::at(bytes, pos) {
        Some(value_quote) => {
            // A key inside a quoted string: the quote after it closes that
            // string (`getpass("Password: ")`), it opens no value.
            let closes_a_string = quote.is_none()
                && Quote::before(before.as_bytes()).is_some_and(|opened| opened.same(value_quote));
            let prose = spaced && quoted_content(text, pos).is_some_and(looks_like_prose);
            (!closes_a_string && !prose).then(|| mask_quoted(text, i, pos))?
        }
        None => mask_plain_value(text, i, pos, spaced, before),
    }
}

/// The unquoted value at `pos`: a reference, a block scalar, a mask
/// already there, or a value masked unless code wrote it.
fn mask_plain_value(text: &str, i: usize, pos: usize, spaced: bool, before: &str) -> Found {
    if let Some(found) = reference::try_reference(text, i, pos) {
        return Some(found);
    }
    if let Some(found) = block::try_block(text, i, pos, before) {
        return Some(found);
    }
    let kept = keep_masked(text, i, pos);
    if kept.is_some() {
        return kept;
    }
    let val_end = scan_while(text, pos, is_unquoted_value_char);
    let value = &text[pos..val_end];
    if value.is_empty() || (spaced && !looks_like_secret(value)) {
        return None;
    }
    Some((format!("{}{MASKED}", &text[i..pos]), val_end))
}

/// Whether `type` and blanks end what was written before the name.
fn declares_type(before: &str) -> bool {
    let bytes = before.as_bytes();
    let i = bytes.len();
    let from = i.saturating_sub(TYPE_KEYWORD.len() + TYPE_BLANKS_MAX);
    let window = &bytes[from..i];
    let Some(word_end) = window.iter().rposition(|&b| b != b' ' && b != b'\t') else {
        return false;
    };
    let word_end = from + word_end + 1;
    let Some(word_start) = word_end.checked_sub(TYPE_KEYWORD.len()) else {
        return false;
    };
    &bytes[word_start..word_end] == TYPE_KEYWORD && is_word_boundary(&before[..word_start])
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
        let before = &lower[..if joined { at - 1 } else { at }];
        let names_a_field = *word == KEY && FIELD_KEY_WORDS.iter().any(|w| before.ends_with(w));
        lower.ends_with(word) && (joined || hump) && !names_a_field
    })
}

pub(super) fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}
