//! What of a scanned file may be printed: its own text could move the
//! cursor, colour the terminal or hide itself. Such a character is shown as
//! its number, `\u{202E}`, which a person can see and look up.

/// How many characters are shown at most.
pub const WIDTH: usize = 120;

/// The first `WIDTH` characters of `text`, safe to print.
pub fn shown(text: &str) -> String {
    let cut = text.chars().nth(WIDTH).is_some();
    let kept: String = text.chars().take(WIDTH).collect();
    let mut shown = escaped(&kept);
    if cut {
        shown.push('…');
    }
    shown
}

/// All of `text`, a path for one, safe to print.
pub fn escaped(text: &str) -> String {
    let mut shown = String::new();
    for c in text.chars() {
        match is_unseen(c) {
            true => shown.push_str(&format!("\\u{{{:04X}}}", c as u32)),
            false => shown.push(c),
        }
    }
    shown
}

/// A character that does something other than show itself.
fn is_unseen(c: char) -> bool {
    c.is_control() || is_invisible(c)
}

/// A character of no width or no look of its own, which a person does not
/// see: it can split a word (`cu\u{200B}rl`), turn text around or hide it.
/// The one list of them, which the rules also take out before they read.
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// A variation selector: after an emoji it only picks how the emoji looks,
/// which is no hiding.
pub fn is_variation(c: char) -> bool {
    matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_seen_is_shown_by_its_number() {
        assert_eq!(shown("cu\u{200B}rl"), "cu\\u{200B}rl");
        assert_eq!(shown("a\u{1b}[2Jb"), "a\\u{001B}[2Jb");
        assert_eq!(shown("x\u{202E}y\u{E0041}"), "x\\u{202E}y\\u{E0041}");
        assert_eq!(shown("\ttab\r"), "\\u{0009}tab\\u{000D}");
        assert_eq!(shown("ünïcødé — ok"), "ünïcødé — ok");
    }

    #[test]
    fn a_long_text_is_cut() {
        let cut = shown(&"a".repeat(500));
        assert_eq!(cut.chars().count(), WIDTH + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(shown(&"a".repeat(WIDTH)), "a".repeat(WIDTH));
        let path = format!("/{}\u{202E}", "d".repeat(300));
        assert_eq!(escaped(&path), format!("/{}\\u{{202E}}", "d".repeat(300)));
    }
}
