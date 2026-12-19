//! A secret's value in YAML on a line below its name (`next_line`):
//! - the name is a list item's `name:` (`- name: DB_PASSWORD`), the value
//!   the same item's `value:` (a Kubernetes `env` entry);
//! - the name is a key that opens a block (`secret:`), the value the
//!   block's own `value:` or `default:`, not one nested deeper.
//!
//! No more than `MAX_LINES` lines below are read; those passed over on the
//! way are masked as any other text is (`mask_inline`).

use super::line::{kept_reference, masked_to, near_line_end, next_line_start};
use super::source::{Rest, judge};
use super::{Found, mask_inline, skip_blanks};

/// How many lines below the name are read: a constant.
const MAX_LINES: usize = 6;

/// The keys that hold the value of an item or a block.
const VALUE_KEYS: &[&str] = &["value", "default"];

/// The list item's mark, and its key that holds the name.
const ITEM: &str = "- ";
const NAME_KEY: &str = "name:";

/// The value of the list item whose `name:` is the secret's name, which
/// ends its line at `end`; `start` is what that line holds before it.
pub(super) fn try_item(text: &str, i: usize, end: usize, start: &str, name: &str) -> Found {
    try_member(text, i, end, item_key_column(start)?, name)
}

/// The value of the block the secret's name at `column` opens, its line
/// ending at `end`, when its first member stands at `first`.
pub(super) fn try_block(
    text: &str,
    i: usize,
    end: usize,
    first: usize,
    column: usize,
    name: &str,
) -> Found {
    let line_start = text[..first].rfind(['\n', '\r']).map_or(0, |at| at + 1);
    let indented = text[line_start..first]
        .bytes()
        .all(|b| b == b' ' || b == b'\t');
    let indent = first - line_start;
    (indented && indent > column).then_some(())?;
    try_member(text, i, end, indent, name)
}

/// The column of the keys of the list item `start` opens with `name:`.
fn item_key_column(start: &str) -> Option<usize> {
    let item = start.trim_start_matches([' ', '\t']).strip_prefix(ITEM)?;
    let key = item.trim_start_matches(' ');
    let after = key.strip_prefix(NAME_KEY)?;
    after
        .bytes()
        .all(|b| b == b' ' || b == b'\t')
        .then_some(start.len() - key.len())
}

/// The first of `VALUE_KEYS` at `column` on the lines below `end`, before
/// one stands left of it, its value masked unless it says where the secret
/// comes from (`source`).
fn try_member(text: &str, i: usize, end: usize, column: usize, name: &str) -> Found {
    let below = next_line_start(text, end);
    let mut at = below;
    for _ in 0..MAX_LINES {
        if at >= text.len() {
            return None;
        }
        let line_end = near_line_end(text, at)?;
        let key = skip_blanks(text.as_bytes(), at);
        if key < line_end {
            if key - at < column {
                return None;
            }
            let value = (key - at == column)
                .then(|| value_of(text, key, line_end))
                .flatten();
            if let Some(value) = value {
                let (masked, next) = match kept_reference(text, at, value, line_end) {
                    Some(kept) => kept,
                    None if judge(text, value, line_end, name) != Rest::Value => return None,
                    None => {
                        let quote = matches!(text.as_bytes()[value], b'"' | b'\'');
                        masked_to(text, at, value + usize::from(quote), line_end)
                    }
                };
                let passed = mask_inline(&text[below..at], super::line::try_named);
                return Some((format!("{}{passed}{masked}", &text[i..below]), next));
            }
        }
        at = next_line_start(text, line_end);
    }
    None
}

/// Where the value of the line's key at `key` starts, when that key is one
/// of `VALUE_KEYS`.
fn value_of(text: &str, key: usize, line_end: usize) -> Option<usize> {
    let line = &text[key..line_end];
    let word = VALUE_KEYS.iter().find(|word| {
        line.get(..word.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(word))
    })?;
    line[word.len()..].strip_prefix(':')?;
    Some(skip_blanks(text.as_bytes(), key + word.len() + 1))
}
