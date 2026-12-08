//! What a value under a secret's name is: a secret, or code, a literal, a
//! path or a placeholder that only says where the secret comes from.
//!
//! Some values are never a secret, however they are written (`is_kept`):
//! `true`, `false`, `null` and the like (`"has_password":true`), and a
//! path to a file (`ssh_key: ~/.ssh/id_rsa.pub`,
//! `GOOGLE_APPLICATION_CREDENTIALS=/path/to/sa.json`): one that starts at
//! the home, the current or the parent folder, or one from the root whose
//! last part has an extension and whose parts hold nothing but letters,
//! digits, `.`, `_` and `-`, which no base64 secret does.
//!
//! An unquoted value written with blanks around its separator (`api_key =
//! x`, `PASSWORD: x`), the way code assigns and types, is a secret
//! (`looks_like_secret`) when it is at least `MIN_LEN` long and is not code:
//!
//! - a call, an index, a generic or a block (`(`, `[`, `{`, `<`, `>`), a
//!   union (`|`), a reference or a pointer (`&`, `*` first), a decorator
//!   (`@` first), a negation (`!` first) or a shell reference (`$` first);
//! - a path of identifiers (`process.env.API_KEY`, `std::env::var`);
//! - a number;
//! - a name or a word of any alphabet without a digit (`YOUR_API_KEY`,
//!   `SecretString`, `XMLHttpRequest`, `обязателен`), unless its letters turn case at random
//!   (`abcDEFghiJKLmnoPQR`): one turn in `TURN_EVERY` characters or more,
//!   over `RANDOM_MIN` at least. A passphrase of lower case letters
//!   (`correcthorsebatterystaple`) cannot be told from a name and is left.
//!
//! Anything else is: `P@ssw0rd2024`, `Winter2024!`, `Tr0ub4dor&3x`.
//!
//! A quoted value with blanks around its separator is masked unless it
//! reads as a sentence (`looks_like_prose`), the text a translation file or
//! a form holds under a secret's name (`"forgotPassword": "Forgot
//! password?"`, `password: 'Password is required'`): two words or more,
//! the first capitalised, letters only (an apostrophe or a hyphen inside a
//! word, punctuation after it), no digit. A single word is not judged a
//! sentence (`"password": "Password"` is masked): one word is what a
//! password is, and a label lost costs less than a password shown. A quoted
//! placeholder is never masked (`is_placeholder`): `"<token>"`,
//! `"{{ secret }}"`, `"%PASSWORD%"`, `"********"`.

/// Shorter values are left: `hunter2` is a weak password and `token1` a
/// variable, and only a length tells them apart from a key.
const MIN_LEN: usize = 8;

/// A name this long or longer may be judged random.
const RANDOM_MIN: usize = 16;

/// A random word turns case about every other letter, a name once a word.
const TURN_EVERY: usize = 4;

/// Values that are never a secret, in any case.
const LITERALS: &[&str] = &["true", "false", "null", "none", "nil", "undefined"];

/// How a placeholder opens, and how it closes.
const PLACEHOLDERS: &[(&str, &str)] = &[("<", ">"), ("{{", "}}"), ("%", "%")];

/// A character that, standing first, makes a value code.
const CODE_FIRST: &[u8] = b"&*@!$#";

/// A character that, anywhere, makes a value code.
const CODE_ANYWHERE: &[u8] = b"()[]{}<>|";

/// Where a relative path starts.
const RELATIVE_STARTS: &[&str] = &["~/", "./", "../"];

/// Whether a value is never a secret, however it is written.
pub(super) fn is_kept(value: &str) -> bool {
    LITERALS.iter().any(|word| value.eq_ignore_ascii_case(word)) || is_file_path(value)
}

pub(super) fn looks_like_secret(value: &str) -> bool {
    let bytes = value.as_bytes();
    let word = is_name(bytes) || value.chars().all(char::is_alphabetic);
    let plain_name = word && !bytes.iter().any(u8::is_ascii_digit);
    bytes.len() >= MIN_LEN
        && !is_kept(value)
        && !is_code(bytes)
        && !is_identifier_path(value)
        && !is_number(bytes)
        && (!plain_name || turns_at_random(bytes))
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

fn is_code(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| CODE_FIRST.contains(b))
        || bytes.iter().any(|b| CODE_ANYWHERE.contains(b))
        || bytes.windows(2).any(|pair| pair == b"::")
}

/// Letters, digits and `_`, starting with a letter or `_`: how code names.
fn is_name(bytes: &[u8]) -> bool {
    bytes
        .first()
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
        && bytes
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_number(bytes: &[u8]) -> bool {
    let digits = bytes.strip_prefix(b"-").unwrap_or(bytes);
    digits
        .iter()
        .all(|&b| b.is_ascii_digit() || b == b'.' || b == b'_')
}

/// Case turns between two letters, one in `TURN_EVERY` characters or more.
pub(super) fn turns_at_random(bytes: &[u8]) -> bool {
    let turns = bytes
        .windows(2)
        .filter(|pair| {
            pair.iter().all(u8::is_ascii_alphabetic)
                && pair[0].is_ascii_uppercase() != pair[1].is_ascii_uppercase()
        })
        .count();
    bytes.len() >= RANDOM_MIN && turns * TURN_EVERY >= bytes.len()
}

/// From the home, the current or the parent folder, or from the root with
/// an extension at its end and plain parts (see the module's text).
fn is_file_path(value: &str) -> bool {
    if RELATIVE_STARTS.iter().any(|from| value.starts_with(from)) {
        return true;
    }
    let Some(rest) = value.strip_prefix('/') else {
        return false;
    };
    let plain = rest
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'));
    let last = rest.rsplit('/').next().unwrap_or_default();
    let extension = last.rsplit_once('.').map(|(_, ext)| ext);
    plain
        && extension
            .is_some_and(|ext| !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// `a.b.c` where every part is a name: at least one dot, since a single
/// word is judged by its digits.
fn is_identifier_path(value: &str) -> bool {
    value.contains('.') && value.split('.').all(|part| is_name(part.as_bytes()))
}

/// Whether a quoted value reads as a sentence rather than a password (see
/// the module's text).
pub(super) fn looks_like_prose(value: &str) -> bool {
    value.contains(' ')
        && value.chars().next().is_some_and(char::is_uppercase)
        && value.split(' ').all(is_prose_word)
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
