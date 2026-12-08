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
//! An unquoted value written with blanks around its separator is masked
//! unless it only says where the secret comes from (`source`).
//!
//! A quoted value with blanks around its separator is masked unless it
//! reads as a sentence (`looks_like_prose`), the text a translation file or
//! a form holds under a secret's name (`"forgotPassword": "Forgot
//! password?"`, `password: 'Password is required'`): two words or more,
//! the first capitalised and one after it not (`"Correct Horse Battery
//! Staple"` is a passphrase), letters only (an apostrophe or a hyphen
//! inside a word, punctuation after it), no digit. A single word is not judged a
//! sentence (`"password": "Password"` is masked): one word is what a
//! password is, and a label lost costs less than a password shown. A quoted
//! placeholder is never masked (`is_placeholder`): `"<token>"`,
//! `"{{ secret }}"`, `"%PASSWORD%"`, `"********"`.

/// Values that are never a secret, in any case.
const LITERALS: &[&str] = &["true", "false", "null", "none", "nil", "undefined"];

/// How a placeholder opens, and how it closes.
const PLACEHOLDERS: &[(&str, &str)] = &[("<", ">"), ("{{", "}}"), ("%", "%")];

/// Where a relative path starts.
const RELATIVE_STARTS: &[&str] = &["~/", "./", "../"];

/// Whether a value is never a secret, however it is written.
pub(super) fn is_kept(value: &str) -> bool {
    LITERALS.iter().any(|word| value.eq_ignore_ascii_case(word)) || is_file_path(value)
}

/// A quoted value that only stands for one (see the module's text).
pub(super) fn is_placeholder(content: &str) -> bool {
    let stars = !content.is_empty() && content.bytes().all(|b| b == b'*');
    stars
        || PLACEHOLDERS.iter().any(|(open, close)| {
            content.len() > open.len() + close.len()
                && content.starts_with(open)
                && content.ends_with(close)
        })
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

/// Whether a quoted value reads as a sentence rather than a password (see
/// the module's text).
pub(super) fn looks_like_prose(value: &str) -> bool {
    let mut words = value.split(' ');
    let first_capital = words
        .next()
        .and_then(|word| word.chars().next())
        .is_some_and(char::is_uppercase);
    first_capital
        && value.split(' ').all(is_prose_word)
        && words.any(|word| word.chars().next().is_some_and(char::is_lowercase))
}

/// Letters, an apostrophe or a hyphen inside, punctuation after.
fn is_prose_word(word: &str) -> bool {
    let word = word.trim_end_matches(PROSE_PUNCTUATION);
    word.chars().next().is_some_and(char::is_alphabetic)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '\'' | '\u{2019}' | '-'))
}

const PROSE_PUNCTUATION: &[char] = &[',', '.', '?', '!', ':', ';', '\u{2026}'];
