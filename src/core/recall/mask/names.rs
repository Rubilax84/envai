//! Whether a name says its value is a secret, judged by its last word, and
//! where such a name stands in text (`name_at`).
//!
//! `password`, `secret`, `token` and the like end a secret's name however
//! it is joined (`dbpassword`, `authToken`); `key`, `auth`, `pwd`, `pass`
//! and `pw` only after `_`, `-` or a capital (`api_key`, `X-Api-Key`,
//! `apiKey`, `DB_PASS`), since inside a word they are ordinary (`monkey`,
//! `bypass`); `pass`, `pwd`, `auth` and `pw` are one alone as well (`pass:
//! x`). A key written with digits for letters is read as letters when a
//! `:` or `=` follows it (`passw0rd: x`).
//! A name that only starts with one stays (`password_field`, `token_count =
//! 3`): it names something about the secret, not the secret. A name in
//! another language ends with one of a few words of its own (`Passwort`,
//! `senha`, `contraseña`, `пароль`, `密码`). `key` after a word that a key is named
//! by (`TOKEN_KEY`, `sort_key`, `primaryKey`) is the name of a field. A name
//! is read as the ASCII it shows (`fold`): `ｐａｓｓｗｏｒｄ`, `pаssword`.
//!
//! In text a name stands as a word of its own (`passport`, `tokenizer`,
//! `secretary` hold none): emphasis or a number around it (`_Password_`,
//! `password1`) is no part of it, and two words may name one secret
//! (`api key`, `private key`, `session id`, `seed phrase`, `signing key`).

use super::fold::{ascii_of, to_ascii};
use super::{MAX_NAME_LEN, is_token_char, scan_capped, skip_blanks};

/// End a secret's name however they are joined to what comes before.
const SECRET_WORDS: &[&str] = &[
    "password",
    "passwords",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "credential",
    "credentials",
    "apikey",
    "accesskey",
    "privatekey",
    "bearer",
    "authorization",
    "cookie",
    "mnemonic",
    "creds",
    // Rails' secret: its last word is `base`, and `openssl rand -hex 32`
    // makes it the 64 hex digits the backstop takes for a SHA-256.
    "secret_key_base",
    // German and Portuguese.
    "passwort",
    "senha",
];

/// End a secret's name once `_` and `-` are taken out of it: `session_id`,
/// `seed-phrase`, `recoveryCodes`.
const JOINED_WORDS: &[&str] = &[
    "sessionid",
    "seedphrase",
    "recoverycode",
    "recoverycodes",
    // A presigned AWS URL's `X-Amz-Signature`: 64 hex digits, a SHA-256's
    // length, which the backstop keeps.
    "amzsignature",
];

/// End a secret's name in another alphabet, in any case: `пароль:`,
/// `Пароль`, `contraseña`.
const OTHER_ALPHABET_WORDS: &[&str] = &[
    "пароль",
    "contraseña",
    "密码",
    "口令",
    "パスワード",
    "비밀번호",
];

/// End a secret's name only as a word of their own.
const COMPOUND_WORDS: &[&str] = &["key", "auth", "pwd", "pass", "pw"];

/// Name a secret alone, in any case, as well as at a name's end.
const WHOLE_NAMES: &[&str] = &["pass", "pwd", "auth", "pw"];

/// Ordinary words of prose and code as well (`tests pass`, `the auth
/// flow`, `cookie consent`): as a name's last word they name a secret only
/// as a label, a colon or `=` after them.
const LABEL_ONLY: &[&str] = &["pass", "pwd", "auth", "cookie"];

/// Two words that name one secret, in any case, blanks between them.
const PHRASES: &[(&str, &str)] = &[
    ("api", "key"),
    ("access", "key"),
    ("private", "key"),
    ("ssh", "key"),
    ("session", "id"),
    ("seed", "phrase"),
    ("recovery", "code"),
    ("recovery", "codes"),
    ("recovery", "words"),
    ("recovery", "phrase"),
    ("seed", "words"),
    ("backup", "code"),
    ("backup", "codes"),
    ("signing", "key"),
    ("encryption", "key"),
    ("master", "key"),
];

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

/// The first byte of every full-width form, its colon `：` among them, and
/// the length of each.
const FULL_WIDTH_LEAD: u8 = 0xEF;
const FULL_WIDTH_LEN: usize = 3;

/// The shell's working folders, written as the shell writes them: no
/// password.
const SHELL_FOLDERS: &[&str] = &["PWD", "OLDPWD"];

/// A secret's name found in text.
pub(super) struct Name {
    /// Where it ends: past the second word of a phrase.
    pub(super) end: usize,
    /// Its last word is one of `LABEL_ONLY`.
    pub(super) label_only: bool,
}

/// The secret's name that starts at `pos`; none when the word there names
/// none or runs past `MAX_NAME_LEN`.
pub(super) fn name_at(text: &str, pos: usize) -> Option<Name> {
    let end = scan_key_name(text, pos)?;
    if SHELL_FOLDERS.contains(&&text[pos..end]) {
        return None;
    }
    let word = core(&text[pos..end]);
    let bytes = text.as_bytes();
    let key_follows = matches!(bytes.get(skip_blanks(bytes, end)), Some(b':' | b'='));
    if names_secret(word) || (key_follows && names_secret_in_digits(word)) {
        let label_only = LABEL_ONLY.iter().any(|w| last_word_is(word, w));
        return Some(Name { end, label_only });
    }
    let end = phrase_end(text, word, end)?;
    Some(Name {
        end,
        label_only: false,
    })
}

/// The end of a key's name from `pos`: token characters and letters of
/// other alphabets (`пароль`), bounded as every name is. Of the full-width
/// forms only a token character's is one (`ｐａｓｓｗｏｒｄ`): `password：x`
/// is a key and its value.
fn scan_key_name(text: &str, pos: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let limit = bytes.len().min(pos + MAX_NAME_LEN + 1);
    let mut end = pos;
    // Byte by byte, as this runs at every position; a character is decoded
    // only where a full-width form may start.
    while end < limit {
        let b = bytes[end];
        if is_token_char(b) || (!b.is_ascii() && b != FULL_WIDTH_LEAD) {
            end += 1;
        } else if b == FULL_WIDTH_LEAD && full_width_token_at(text, end) {
            end += FULL_WIDTH_LEN;
        } else {
            break;
        }
    }
    (end > pos && end - pos <= MAX_NAME_LEN).then_some(end)
}

/// Whether the full-width form at `pos` is a token character's.
fn full_width_token_at(text: &str, pos: usize) -> bool {
    text[pos..]
        .chars()
        .next()
        .and_then(ascii_of)
        .is_some_and(|a| is_token_char(a as u8))
}

/// A word without the emphasis, the dashes and the number around it:
/// `_Password_`, `--token`, `password1`, `password_2`.
pub(super) fn core(word: &str) -> &str {
    word.trim_start_matches(['_', '-'])
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-')
}

/// Whether `name`'s last word is `word`, in any case: all of it, or after a
/// `_`, a `-` or a capital.
fn last_word_is(name: &str, word: &str) -> bool {
    name.eq_ignore_ascii_case(word) || ends_with_word(name, &name.to_ascii_lowercase(), word)
}

/// Past the second word of a phrase whose first word is `first`, which
/// ends at `end`: blanks, then a word of its own.
fn phrase_end(text: &str, first: &str, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let second_start = skip_blanks(bytes, end);
    let second_end = scan_capped(text, second_start, |b| b.is_ascii_alphabetic())?;
    let second = &text[second_start..second_end];
    let whole = bytes.get(second_end).is_none_or(|&b| !is_token_char(b));
    let joined = PHRASES
        .iter()
        .any(|(one, two)| first.eq_ignore_ascii_case(one) && second.eq_ignore_ascii_case(two));
    (second_start > end && whole && joined).then_some(second_end)
}

/// Whether `word` is a name alone, as a header's cell holds: token
/// characters only.
pub(super) fn is_bare_name(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(is_token_char)
}

/// Whether a key's last word says its value is a secret.
pub(super) fn names_secret(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    if let Some(shown) = to_ascii(name) {
        return names_secret(&shown);
    }
    let lower = name.to_ascii_lowercase();
    let joined: String = lower.chars().filter(|c| !matches!(c, '_' | '-')).collect();
    if SECRET_WORDS.iter().any(|word| lower.ends_with(word))
        || JOINED_WORDS.iter().any(|word| joined.ends_with(word))
        || WHOLE_NAMES.contains(&lower.as_str())
    {
        return true;
    }
    if !name.is_ascii() {
        let lower = name.to_lowercase();
        return OTHER_ALPHABET_WORDS
            .iter()
            .any(|word| lower.ends_with(word));
    }
    COMPOUND_WORDS
        .iter()
        .any(|word| ends_with_word(name, &lower, word))
}

/// What a digit stands for when a key is written with digits for letters
/// (`passw0rd`, `s3cr3t`, `t0k3n`). A name's number at its end is no letter
/// and is cut off before (`core`).
const DIGIT_LETTERS: &[(char, char)] = &[
    ('0', 'o'),
    ('1', 'i'),
    ('3', 'e'),
    ('4', 'a'),
    ('5', 's'),
    ('7', 't'),
];

/// Whether `name` names a secret once its digits are read as letters. Only
/// a key's name is read so (`passw0rd: x`): a password such as
/// `S3cr3t!Pa55w0rd` is spelled the same way.
fn names_secret_in_digits(name: &str) -> bool {
    let letter = |c: char| DIGIT_LETTERS.iter().find(|(digit, _)| *digit == c);
    let read: String = name
        .chars()
        .map(|c| letter(c).map_or(c, |&(_, letter)| letter))
        .collect();
    names_secret(&read)
}

/// Whether `name` ends with `word` as a word of its own, and not as the key
/// of a field.
fn ends_with_word(name: &str, lower: &str, word: &str) -> bool {
    let Some(at) = lower.len().checked_sub(word.len()).filter(|&at| at > 0) else {
        return false;
    };
    let bytes = name.as_bytes();
    let lower = lower.as_bytes();
    let joined = matches!(bytes[at - 1], b'_' | b'-');
    let hump = bytes[at].is_ascii_uppercase() && !bytes[at - 1].is_ascii_uppercase();
    let before = &lower[..if joined { at - 1 } else { at }];
    let names_a_field = word == KEY
        && FIELD_KEY_WORDS
            .iter()
            .any(|w| before.ends_with(w.as_bytes()));
    lower.ends_with(word.as_bytes()) && (joined || hump) && !names_a_field
}
