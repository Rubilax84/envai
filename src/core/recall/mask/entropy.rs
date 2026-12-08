//! The backstop after every named rule: any piece of text that reads as
//! random (`random`) is masked, whatever introduces it, so a key in a form
//! no rule knows is masked still. A piece runs between whitespace, quotes,
//! brackets and the separators of keys, values and lists; a piece holding
//! `/` is masked whole when random and no part of it is plain (a key in
//! base64), else each random part alone (a key in a path).
//! One pass over the text, each piece read a bounded number of times.

use super::MASKED;
use super::random::{is_plain, is_random};

/// What ends a piece. `/`, `+`, `-`, `_`, `.`, `!` and `%` do not: they occur
/// inside keys (base64, URL-safe base64, passwords, percent-encoding).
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
                | '@'
                | '&'
                | '?'
                | '#'
                | '$'
                | '*'
        )
}

pub(super) fn mask_random(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if ends_piece(c) {
            push_piece(&mut out, &text[start..at]);
            out.push(c);
            start = at + c.len_utf8();
        }
    }
    push_piece(&mut out, &text[start..]);
    out
}

fn push_piece(out: &mut String, piece: &str) {
    if !piece.contains('/') {
        match is_random(piece) {
            true => out.push_str(MASKED),
            false => out.push_str(piece),
        }
        return;
    }
    let parts = || piece.split('/').filter(|part| !part.is_empty());
    if is_random(piece) && !parts().any(is_plain) {
        out.push_str(MASKED);
        return;
    }
    for (n, segment) in piece.split('/').enumerate() {
        if n > 0 {
            out.push('/');
        }
        match is_random(segment) {
            true => out.push_str(MASKED),
            false => out.push_str(segment),
        }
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
                "a/ZJr3J1TWDtkwtDDb/xHKas1VOqg6YYZYn9ZhyiA4",
                "a/[masked]/[masked]",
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
            "",
        ] {
            assert_eq!(mask_random(text), text);
        }
    }
}
