//! A secret's name in prose or text (`names`): once one stands on a line,
//! everything after it to the line's end is masked, whatever marks,
//! quotes, punctuation or separators stand between (`follow`):
//! `**Password:** x`, `- **Password**: \`x\``, `the password is x`,
//! `root password x`, `<Password>x</Password>`, `DB_PASSWORD=x`. The marks
//! that close what the value stood in stay (`"[masked]",`, `| [masked] |`).
//!
//! Kept, so that code stays readable:
//! - a name used in code (`password.length`, `getToken()`, `$TOKEN`,
//!   `process.env.TOKEN`), unless a label's `:` or `=` follows it
//!   (`self.password = x`);
//! - a rest of the line that only says where the secret comes from
//!   (`source`): `api_key = process.env.API_KEY`, `password: string`,
//!   `token: ${{ secrets.TOKEN }}`; a shell default is masked alone
//!   (`${DB_PASSWORD:-[masked]}`);
//! - a name a declaration gives a type or a function (`type Token = ...`,
//!   `struct Password {`, `impl Token for X`);
//! - a name inside a string that closes with nothing after it
//!   (`getpass("Password: ")`).
//!
//! A word that is ordinary as well (`pass`, `auth`, `cookie`) names a
//! secret only as a label. A quoted value left open runs on to the line
//! that closes it (`quote`). When nothing follows the name, or only a
//! trailing `\` or a comment, its value may be on the next line
//! (`next_line`).

use super::follow::{Follow, follow};
use super::names::{core, name_at};
use super::next_line::{leaves_value_below, try_next_line};
use super::quote::Quote;
use super::source::{CLOSERS, Rest, judge};
use super::{Found, MASKED, last_char, reference};

/// What a line is read for before it is masked: past this, its end is
/// looked for only to mask up to it.
const MAX_LOOK: usize = 256;

/// After these, a name is used in code, not a label: `obj.token`,
/// `$TOKEN`, `${TOKEN}`, `%TOKEN%`, `a/token`, `auth::token`,
/// `self->token`; a long flag's value is `flags`' (`--token x`).
const REFERRED_BY: &[&str] = &[".", "$", "${", "%", "/", "::", "->", "--"];

/// Words that declare a type, a function or an import.
const DECLARING: &[&str] = &[
    "type",
    "struct",
    "enum",
    "class",
    "interface",
    "trait",
    "impl",
    "fn",
    "def",
    "func",
    "function",
    "import",
];

/// How a declaration goes on after the name it declares.
const DECLARED: &[&str] = &[
    "{",
    "(",
    "<",
    "=",
    ":",
    ";",
    ",",
    "extends",
    "implements",
    "for",
    "where",
    "from",
];

/// How far back a declaring word is looked for: a constant.
const MAX_DECLARING: usize = 24;

/// The secret's name at `i`, and the rest of its line masked.
pub(super) fn try_named(text: &str, i: usize, before: &str) -> Found {
    let starts_a_word = last_char(before).is_none_or(|c| !c.is_alphanumeric() && c != '_');
    if !starts_a_word || text.as_bytes()[i] == b'-' {
        return None;
    }
    let name = name_at(text, i)?;
    let key = core(&text[i..name.end]);
    let follow = follow(text, name.end, before, Quote::before(before.as_bytes()))?;
    let referred = REFERRED_BY.iter().any(|mark| before.ends_with(mark));
    // A name quoted whole is a label only with a separator after it:
    // `"password": x`, not `grep "password" src/`.
    if (name.label_only || referred || follow.quoted) && !follow.labelled {
        return None;
    }
    // A line longer than is read is masked to its end: no reference.
    let Some(line_end) = near_line_end(text, follow.start) else {
        return mask_value(text, i, &follow, line_end(text, follow.start));
    };
    if declares(before, text[name.end..line_end].trim_start()) {
        return None;
    }
    if let Some(kept) = kept_reference(text, i, follow.start, line_end) {
        return Some(kept);
    }
    let region_end = region_end(text, &follow, line_end);
    // A quoted value is judged with its quotes: what they hold, or the
    // command a backtick runs.
    match judge(text, follow.value, region_end, key) {
        Rest::Source => None,
        Rest::Nothing if follow.inside.is_some() => None,
        Rest::Nothing => try_next_line(text, i, line_end, key, before, follow.colon),
        Rest::Value if leaves_value_below(&text[follow.value..region_end]) => {
            try_next_line(text, i, line_end, key, before, follow.labelled)
                .or_else(|| mask_value(text, i, &follow, region_end))
        }
        Rest::Value => mask_value(text, i, &follow, region_end),
    }
}

/// [`try_named`] for a name that a label's `:` or `=` follows, alone.
pub(super) fn try_labelled(text: &str, i: usize, before: &str) -> Found {
    let name = name_at(text, i)?;
    let follow = follow(text, name.end, before, Quote::before(before.as_bytes()))?;
    follow.labelled.then(|| try_named(text, i, before))?
}

/// Where the value ends: the string the name stands in closes, an XML tag
/// closes, or else the line ends.
fn region_end(text: &str, follow: &Follow, line_end: usize) -> usize {
    let string = follow
        .inside
        .and_then(|q| q.line_close(text.as_bytes(), follow.start, line_end));
    let tag = || {
        follow
            .tag
            .then(|| text[follow.start..line_end].find("</"))
            .flatten()
    };
    string
        .or_else(|| tag().map(|at| follow.start + at))
        .unwrap_or(line_end)
}

/// From `i` to `line_end` (the line's, or the string's the name stands in)
/// with the value from `follow.start` masked; a quoted value left open
/// masked to the line that closes it.
fn mask_value(text: &str, i: usize, follow: &Follow, line_end: usize) -> Found {
    if let Some(q) = follow.opened {
        let bytes = text.as_bytes();
        if q.line_close(bytes, follow.start, line_end).is_none() && line_end < bytes.len() {
            return q.mask(text, i, follow.start - q.len());
        }
    }
    Some(masked_to(text, i, follow.start, line_end))
}

/// `text[from..start]`, a mask for what stands from `start` to `end`, and
/// the marks that close it. A value masked before is passed over as it
/// stands, so masking twice changes nothing.
pub(super) fn masked_to(text: &str, from: usize, start: usize, end: usize) -> (String, usize) {
    if only_masks(&text[start..end]) {
        return (text[from..end].to_owned(), end);
    }
    let tail = tail_start(text, start, end);
    (
        format!("{}{MASKED}{}", &text[from..start], &text[tail..end]),
        end,
    )
}

/// Where the closing marks and blanks that end `text[start..end]` begin;
/// the `]` of a mask is no closing mark.
fn tail_start(text: &str, start: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    let mut at = end;
    while at > start && closes(bytes[at - 1]) && !text[..at].ends_with(MASKED) {
        at -= 1;
    }
    at
}

/// Whether nothing but masks and closing marks stands in `region`: it was
/// masked before.
fn only_masks(region: &str) -> bool {
    region.contains(MASKED) && region.split(MASKED).all(|part| part.bytes().all(closes))
}

/// What ends a value without being part of it: a closing mark, a blank,
/// the escape of a closing quote (`\"`); never `>`, which ends `=>` as
/// often as a tag.
fn closes(b: u8) -> bool {
    (CLOSERS.contains(&b) && b != b'>') || b.is_ascii_whitespace() || b == b'\\'
}

/// A shell reference with a default standing alone after the name, the
/// default masked (`reference`): `${DB_PASSWORD:-[masked]}`.
pub(super) fn kept_reference(text: &str, i: usize, start: usize, line_end: usize) -> Found {
    if !text[start..].starts_with("${") {
        return None;
    }
    let (emit, end) = reference::try_reference(text, i, start)?;
    let rest = &text[end..line_end];
    rest.bytes()
        .all(closes)
        .then(|| (format!("{emit}{rest}"), line_end))
}

/// The end of the line `pos` stands in: its `\r` or `\n`, or the text's.
pub(super) fn line_end(text: &str, pos: usize) -> usize {
    let bytes = text.as_bytes();
    let found = bytes[pos..].iter().position(|&b| b == b'\n' || b == b'\r');
    found.map_or(bytes.len(), |at| pos + at)
}

/// The same within `MAX_LOOK`; none for a line that goes on further.
pub(super) fn near_line_end(text: &str, pos: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let near = bytes.len().min(pos + MAX_LOOK);
    let found = bytes[pos..near]
        .iter()
        .position(|&b| b == b'\n' || b == b'\r');
    found
        .map(|at| pos + at)
        .or((near == bytes.len()).then_some(near))
}

/// Past the line break at `end`: `\r\n`, `\n` or `\r`.
pub(super) fn next_line_start(text: &str, end: usize) -> usize {
    end + match &text.as_bytes()[end..] {
        [b'\r', b'\n', ..] => 2,
        [b'\n' | b'\r', ..] => 1,
        _ => 0,
    }
}

/// Whether a word that declares a type, a function or an import stands
/// just before the name, and the rest goes on as a declaration does.
fn declares(before: &str, rest: &str) -> bool {
    let bytes = before.as_bytes();
    let window = &bytes[bytes.len().saturating_sub(MAX_DECLARING)..];
    let trimmed = window.trim_ascii_end();
    if window[trimmed.len()..]
        .iter()
        .any(|&b| b == b'\n' || b == b'\r')
    {
        return false;
    }
    if trimmed.len() == window.len() {
        return false;
    }
    let word_start = trimmed
        .iter()
        .rposition(|b| !b.is_ascii_alphabetic())
        .map_or(0, |at| at + 1);
    let whole = word_start > 0 || window.len() == bytes.len();
    let word = &trimmed[word_start..];
    let declaring = whole && DECLARING.iter().any(|w| w.as_bytes() == word);
    declaring && (rest.is_empty() || DECLARED.iter().any(|d| rest.starts_with(d)))
}
