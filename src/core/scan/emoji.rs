//! The character of no width that joins two emoji into one picture (a
//! family, a flag): it splits no word and hides nothing.

/// Joins what stands before it with what stands after it.
const JOINER: char = '\u{200D}';
/// Has the character before it shown as a picture.
const AS_PICTURE: char = '\u{FE0F}';

/// Whether the character `c` at `at` in `text` is one joiner between two
/// emoji.
pub fn is_joined(text: &str, at: usize, c: char) -> bool {
    if c != JOINER {
        return false;
    }
    let mut before = text[..at].chars().rev();
    let before = match before.next() {
        Some(AS_PICTURE) => before.next(),
        other => other,
    };
    let after = text[at + c.len_utf8()..].chars().next();
    before.is_some_and(is_emoji) && after.is_some_and(is_emoji)
}

/// The pictures, and the signs older than emoji that are joined to them
/// (♂, ⚕, ❤, ↔, ⬛).
fn is_emoji(c: char) -> bool {
    matches!(
        c,
        '\u{2194}'..='\u{21AA}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2B05}'..='\u{2B55}'
            | '\u{1F300}'..='\u{1FAFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(text: &str) -> Vec<bool> {
        let joiners = text.char_indices().filter(|(_, c)| *c == JOINER);
        joiners.map(|(at, c)| is_joined(text, at, c)).collect()
    }

    #[test]
    fn a_joiner_is_let_be_only_between_two_emoji() {
        for (text, each) in [
            ("👩\u{200D}💻", vec![true]),
            ("👩🏽\u{200D}🚀", vec![true]),
            ("👨\u{200D}👩\u{200D}👧", vec![true, true]),
            ("❤\u{FE0F}\u{200D}🔥", vec![true]),
            ("🙂\u{200D}↔\u{FE0F}", vec![true]),
            ("🐦\u{200D}⬛", vec![true]),
            ("👩\u{200D}\u{200D}💻", vec![false, false]),
            ("👩\u{200D}", vec![false]),
            ("\u{200D}💻", vec![false]),
            ("👩\u{200D}a", vec![false]),
            ("a\u{200D}💻", vec![false]),
            ("a\u{FE0F}\u{200D}💻", vec![false]),
            ("👩\u{FE0F}\u{FE0F}\u{200D}💻", vec![false]),
            ("cu\u{200D}rl", vec![false]),
        ] {
            assert_eq!(joined(text), each, "{text:?}");
        }
        assert!(!is_joined("👩\u{200B}💻", 4, '\u{200B}'));
    }
}
