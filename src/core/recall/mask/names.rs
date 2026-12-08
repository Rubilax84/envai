//! Whether a key's name says its value is a secret, judged by its last
//! word. `password`, `secret`, `token` and the like end a secret's name
//! however it is joined (`dbpassword`, `authToken`); `key`, `auth`, `pwd`
//! and `pass` only after `_`, `-` or a capital (`api_key`, `X-Api-Key`,
//! `apiKey`, `DB_PASS`), since alone they are ordinary (`key: value` in
//! prose, the shell's `PWD`, `bypass`); `pass` is one alone as well
//! (`pass: x`). A name that only starts with one stays
//! (`password_field`, `token_count = 3`): it names something about the
//! secret, not the secret.
//!
//! A name in another language ends with one of a few words of its own
//! (`Passwort`, `senha`, `contraseña`, `пароль`).
//!
//! `key` after a word that a key is named by (`TOKEN_KEY`, `sort_key`,
//! `primaryKey`) is the name of a field, not a secret.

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
    // Rails' secret: its last word is `base`, and `openssl rand -hex 32`
    // makes it the 64 hex digits the backstop takes for a SHA-256.
    "secret_key_base",
    // German and Portuguese.
    "passwort",
    "senha",
];

/// End a secret's name in another alphabet, in any case: `пароль:`,
/// `Пароль`, `contraseña`.
const OTHER_ALPHABET_WORDS: &[&str] = &["пароль", "contraseña"];

/// End a secret's name only as a word of their own.
const COMPOUND_WORDS: &[&str] = &["key", "auth", "pwd", "pass"];

/// Name a secret alone, in any case, as well as at a name's end.
const WHOLE_NAMES: &[&str] = &["pass"];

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

/// Whether a key's last word says its value is a secret.
pub(super) fn names_secret(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if SECRET_WORDS.iter().any(|word| lower.ends_with(word))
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
