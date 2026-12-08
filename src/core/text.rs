//! Text that somebody else wrote, on its way to the terminal.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

const REPLACEMENT: char = '\u{FFFD}';

/// A field another program may one day write otherwise: what is not a text
/// is taken for not said, and the rest of what it wrote is still read.
pub fn text_or_nothing<'de, D: Deserializer<'de>>(said: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(said)? {
        Value::String(text) => Some(text),
        _ => None,
    })
}

/// A folder's name or an account's company can carry codes that clear the
/// screen, fill the clipboard or turn the line around. None reach the terminal.
pub fn printable(text: &str) -> String {
    printable_but(text, &[])
}

/// The same for several lines.
pub fn printable_lines(text: &str) -> String {
    printable_but(text, &['\n'])
}

/// The same for what someone else's session wrote, read back whole: its
/// lines and tabs kept, a Windows line end read as a line end. An escape
/// in it (a title, the clipboard, a cleared screen) never reaches the
/// terminal.
pub fn printable_text(text: &str) -> String {
    printable_but(&text.replace("\r\n", "\n"), &['\n', '\t'])
}

fn printable_but(text: &str, kept: &[char]) -> String {
    text.chars()
        .map(|c| match commands(c) && !kept.contains(&c) {
            true => REPLACEMENT,
            false => c,
        })
        .collect()
}

/// `text` in single quotes, as a POSIX shell reads it back unchanged: a
/// quote inside ends the quoting, is given escaped, and starts it again.
pub fn single_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A name that can be typed without quotes. Latin letters and others are
/// not mixed in one: `wоrk` with a Cyrillic `о` would look like `work`.
pub fn is_plain_name(name: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    let latin = name.chars().any(|c| c.is_ascii_alphabetic());
    let other = name.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
    name.chars().count() <= 24
        && name.chars().all(plain)
        && name.starts_with(char::is_alphanumeric)
        && !(latin && other)
}

fn commands(c: char) -> bool {
    let turns =
        matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    c.is_control() || turns
}
