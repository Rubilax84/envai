//! The backstop after every named rule: any piece of text that reads as
//! random (`random`) is masked, whatever introduces it, so a key in a form
//! no rule knows is masked still. A piece runs between whitespace, quotes,
//! brackets and the separators of keys, values and lists; a password's
//! symbols do not end it, nor do the marks that join a key's parts in
//! base64 (`/`, `+`), so a key is judged whole. A piece is masked whole when
//! random, no part of it is a word (`is_plain`) and it is no path of names
//! (`names_a_path`), else each random segment alone (a key in a path,
//! after a user's `@`). A query's `&` or
//! `?` before a name and `=` ends a piece (`?v=`, `&t=`).
//! One pass over the text, each piece read a bounded number of times.

use super::random::{SYMBOLS, is_plain, is_random};
use super::{MASKED, scan_capped};

/// What ends a piece. A password's symbols, `/`, `+`, `-`, `_` and `.` do
/// not: they occur inside keys (base64, URL-safe base64, passwords,
/// percent-encoding).
fn ends_piece(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '`'
                | '='
                | ':'
                | ','
                | ';'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '|'
                | '\\'
        )
}

/// What starts a query's parameter: `&` or `?` before a name and `=`.
const QUERY_MARKS: &[u8] = b"&?";

/// Whether the `&` or `?` at `at` starts a query's parameter.
fn starts_parameter(text: &str, at: usize) -> bool {
    let bytes = text.as_bytes();
    if !QUERY_MARKS.contains(&bytes[at]) {
        return false;
    }
    let name_char = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    scan_capped(text, at + 1, name_char)
        .is_some_and(|end| end > at + 1 && bytes.get(end) == Some(&b'='))
}

pub(super) fn mask_random(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if ends_piece(c) || starts_parameter(text, at) {
            push_piece(&mut out, &text[start..at]);
            out.push(c);
            start = at + c.len_utf8();
        }
    }
    push_piece(&mut out, &text[start..]);
    out
}

/// What parts a piece's segments: `/`, `+` and a password's symbols, not
/// the `-`, `_` and `.` inside a name.
fn parts_segments(c: char) -> bool {
    c == '/' || c == '+' || u8::try_from(c).is_ok_and(|b| SYMBOLS.contains(&b))
}

fn push_piece(out: &mut String, piece: &str) {
    let mut words = piece
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    if is_random(piece) && !words.any(is_plain) && !names_a_path(piece) {
        out.push_str(MASKED);
        return;
    }
    let mut start = 0;
    for (at, c) in piece.char_indices().filter(|&(_, c)| parts_segments(c)) {
        push_segment(out, &piece[start..at]);
        out.push(c);
        start = at + c.len_utf8();
    }
    push_segment(out, &piece[start..]);
}

/// Marks that join the parts of a key in base64, and those that join the
/// words of a name, which no key in base64 holds with them.
const BASE64_MARKS: &[char] = &['/', '+'];
const NAME_MARKS: &[char] = &['.', '-', '_'];

/// Whether a piece joins its segments as base64 does and its words as a
/// name does at once: a path of names (`aws-lc/src/kdf/kbkdf.rs`), not one key.
fn names_a_path(piece: &str) -> bool {
    piece.contains(BASE64_MARKS) && piece.contains(NAME_MARKS)
}

fn push_segment(out: &mut String, segment: &str) {
    match is_random(segment) {
        true => out.push_str(MASKED),
        false => out.push_str(segment),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_random_pieces_wherever_they_stand() {
        for (text, masked) in [
            ("Token 8f86bebb2737f6a6f0fb23c6f5da2cec", "Token [masked]"),
            ("-pS3cr3t!Pa55w0rd shop", "[masked] shop"),
            (
                "auth=(\"admin\", \"S3cr3t!Pa55w0rd\"))",
                "auth=(\"admin\", \"[masked]\"))",
            ),
            (
                "<PasswordHash>S3cr3t!Pa55w0rd</PasswordHash>",
                "<PasswordHash>[masked]</PasswordHash>",
            ),
            ("ZJr3J1TWDtkwtDDb/xHKas1VOqg6YYZYn9ZhyiA4", "[masked]"),
            ("deploy@x7Kq9Lm2Kp7Z", "deploy@[masked]"),
            (
                "files/ZJr3J1TWDtkwtDDb/xHKas1VOqg6YYZYn9ZhyiA4",
                "files/[masked]/[masked]",
            ),
            // No word among its parts: one key, however short a part.
            ("a/ZJr3J1TWDtkwtDDb/xHKas1VOqg6YYZYn9ZhyiA4", "[masked]"),
            ("aEaQOalo0XLGCCODhtg+DPN/4C+JgwGyvsdVmPRS==", "[masked]=="),
            // A password's symbols join it into one piece.
            ("use Xk9$mPq2&vL7#nR4 for it", "use [masked] for it"),
            ("deploy+x7Kq9Lm2Kp7Z", "deploy+[masked]"),
            // Names joined into a path: each segment alone.
            (
                "aws-lc-rs/src/kdf/kbkdf.rs/ZJr3J1TWDtkwtDDb",
                "aws-lc-rs/src/kdf/kbkdf.rs/[masked]",
            ),
            (
                "https://x.example/files/8f86bebb2737f6a6f0fb23c6f5da2cec/view",
                "https://x.example/files/[masked]/view",
            ),
        ] {
            assert_eq!(mask_random(text), masked, "{text}");
        }
    }

    #[test]
    fn leaves_words_paths_hashes_and_masks_alone() {
        for text in [
            "cargo build --release --target aarch64-apple-darwin",
            "https://github.com/acme/app/blob/main/src/auth/token.rs",
            "commit 9a1b2c3d4e5f60718293a4b5c6d7e8f901234567 fixed it",
            "uuid = \"123e4567-e89b-12d3-a456-426614174000\"",
            "password=[masked] and Token [masked]",
            "é€😀 plain words",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "https://example.com/search?q=rust+linear+time+masking&hl=en",
            "someone@mail.example.org & someone@example.com",
            "",
        ] {
            assert_eq!(mask_random(text), text);
        }
    }

    #[test]
    fn a_query_parameter_starts_a_piece_and_a_bare_mark_does_not() {
        let text = "x?v=1&t=2&3&=4";
        let starts: Vec<usize> = (0..text.len())
            .filter(|&at| starts_parameter(text, at))
            .collect();
        assert_eq!(starts, [1, 5]);
        let long = format!("&{}=", "n".repeat(65));
        assert!(!starts_parameter(&long, 0), "a name is bounded");
    }
}
