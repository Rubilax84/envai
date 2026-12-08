//! What joins a key to its value (`key_value`): `=`, `:`, `:=` or `=>` in
//! code and configuration; in prose a word, `the password is x`, `secret
//! was: x`; in a markdown table the next cell, `| password | x |`. Prose
//! and tables are read as code is, blanks around the separator.

use super::quote::Quote;
use super::skip_blanks;

/// Words that join a key to its value in prose: `the password is x`.
const PROSE_SEPARATORS: &[&str] = &["is", "was"];

/// Separates a markdown table's cells: `| password | x |`.
const CELL: u8 = b'|';

/// Whether the key starts a markdown table's cell: `|` and blanks before it.
pub(super) fn opens_a_cell(before: &str) -> bool {
    before.trim_end_matches([' ', '\t']).ends_with(CELL as char)
}

/// Past `=`, `:`, `:=` or `=>`, and whether a blank stands on either side
/// of it; `==` and `::` are code, not an assignment, `=>` is an arrow
/// unless a quote follows it, and a line's end leaves nothing to mask.
/// A prose word (`is`, `was`, a colon after it allowed) and, for a key
/// that opens a cell, the cell's `|` separate as well, a blank after them.
pub(super) fn separator_end(bytes: &[u8], name_end: usize, in_cell: bool) -> Option<(usize, bool)> {
    let mut pos = skip_blanks(bytes, name_end);
    let blank_before = pos > name_end;
    if let Some(word_end) = prose_separator_end(bytes, pos) {
        return blank_then_value(bytes, word_end);
    }
    if in_cell && bytes.get(pos) == Some(&CELL) {
        return blank_then_value(bytes, pos + 1);
    }
    let sep = *bytes.get(pos)?;
    if sep != b'=' && sep != b':' {
        return None;
    }
    pos += 1;
    let mut arrow = false;
    match (sep, bytes.get(pos)) {
        (b':', Some(b'=')) => pos += 1,
        (b'=', Some(b'>')) => {
            pos += 1;
            arrow = true;
        }
        (_, Some(b'=' | b'>' | b':')) => return None,
        _ => {}
    }
    let value_start = skip_blanks(bytes, pos);
    let first = *bytes.get(value_start)?;
    let spaced = blank_before || value_start > pos;
    if arrow && Quote::at(bytes, value_start).is_none() {
        return None;
    }
    (first != b'\n' && first != b'\r').then_some((value_start, spaced))
}

/// Past a prose separator at `pos` and a colon right after it. A name
/// takes in the letters glued to it (`passwordis`), so the word stands
/// after a blank; `blank_then_value` asks for one after it.
fn prose_separator_end(bytes: &[u8], pos: usize) -> Option<usize> {
    let word = PROSE_SEPARATORS.iter().find(|word| {
        bytes
            .get(pos..pos + word.len())
            .is_some_and(|said| said.eq_ignore_ascii_case(word.as_bytes()))
    })?;
    let end = pos + word.len();
    Some(end + usize::from(bytes.get(end) == Some(&b':')))
}

/// The value after the blanks at `pos`, read as spaced: none without a
/// blank before it or with a line's end there.
fn blank_then_value(bytes: &[u8], pos: usize) -> Option<(usize, bool)> {
    let value_start = skip_blanks(bytes, pos);
    let first = *bytes.get(value_start)?;
    (value_start > pos && first != b'\n' && first != b'\r').then_some((value_start, true))
}
