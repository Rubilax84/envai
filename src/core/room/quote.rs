//! Somebody's text beside envai's own words: each of its lines is marked, so
//! that a heading, or anything else envai says, stands only where envai
//! itself wrote it.

use crate::core::text::printable;

/// What each line of a quoted text begins with, and no line of envai's.
pub const MARK: &str = ">";

/// Whatever some reader takes for the end of a line: a terminal, a model or
/// an editor each knows others.
const LINE_ENDS: [char; 10] = [
    '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// The lines of `text` by every kind of line end; the empty ones at its end
/// are left out.
pub fn lines(text: &str) -> Vec<String> {
    let text = text.trim_end().replace("\r\n", "\n");
    text.split(LINE_ENDS).map(str::to_owned).collect()
}

/// `text` with every line of it marked.
pub fn quoted(text: &str) -> String {
    let mark = |line: &String| match line.is_empty() {
        true => MARK.to_owned(),
        false => format!("{MARK} {line}"),
    };
    let lines: Vec<String> = lines(text).iter().map(mark).collect();
    lines.join("\n")
}

/// `text` as a part of one line of envai's: it ends no line and holds no
/// code for the terminal.
pub fn one_line(text: &str) -> String {
    printable(&text.replace(LINE_ENDS, "\u{FFFD}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_marked_whatever_ends_it() {
        for end in LINE_ENDS {
            assert_eq!(quoted(&format!("a{end}{end}b")), "> a\n>\n> b", "{end:?}");
            assert_eq!(one_line(&format!("a{end}b")), "a\u{FFFD}b", "{end:?}");
        }
        assert_eq!(quoted("a\r\nb"), "> a\n> b", "one line end, not two");
        assert_eq!(quoted("a\n\r\nb"), "> a\n>\n> b");
    }

    #[test]
    fn what_is_blank_at_the_end_is_left_out_and_an_empty_text_is_one_line() {
        assert_eq!(quoted("a\n\n \n"), "> a");
        assert_eq!(quoted(""), ">");
        assert_eq!(quoted("  a"), ">   a", "how it is set in is kept");
    }

    #[test]
    fn a_part_of_a_line_holds_no_code_for_the_terminal() {
        assert_eq!(one_line("a\u{1b}[2Jb"), "a\u{FFFD}[2Jb");
    }
}
