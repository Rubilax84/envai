//! Characters that show nothing are taken out before anything is matched:
//! zero-width spaces and joiners, the word joiner, the byte-order mark, a
//! soft hyphen and the marks that turn the direction of text. One put
//! inside a token (`sk_live_` and a zero-width space before the rest) would
//! hide it from every rule, and printed it looks the same.

use std::borrow::Cow;

/// Whether `c` shows nothing: one of Unicode's format characters a reader
/// never sees.
fn shows_nothing(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// `text` without the characters that show nothing.
pub(super) fn strip(text: &str) -> Cow<'_, str> {
    if text.chars().any(shows_nothing) {
        Cow::Owned(text.chars().filter(|&c| !shows_nothing(c)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_out_what_shows_nothing_and_keeps_the_rest() {
        assert_eq!(
            strip("a\u{200B}b\u{FEFF}c\u{00AD}d\u{202E}e\u{2060}f\u{2066}g\u{180E}h"),
            "abcdefgh"
        );
        assert_eq!(strip("é€😀 plain"), "é€😀 plain");
        assert!(matches!(strip("plain"), Cow::Borrowed(_)));
    }
}
