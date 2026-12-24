//! The lines of a text beside the same lines as the file holds them. What
//! excuses a line is asked only of one that is the same in both: where a
//! character without a look was taken out, a line joined, a look-alike
//! letter folded or a variable put in, the line may have been made to look
//! excused.

use std::str::Split;

use super::checks::Text;

/// One line of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    /// Where it starts in the text.
    pub from: usize,
    pub text: &'a str,
    /// It is in the file just so.
    pub as_written: bool,
}

/// The lines of a text, gone through once from the top.
pub struct Lines<'a> {
    clean: Split<'a, char>,
    raw: Split<'a, char>,
    line: Line<'a>,
}

impl<'a> Lines<'a> {
    pub fn of(text: &Text<'a>) -> Self {
        let mut clean = text.clean.split('\n');
        let mut raw = text.raw.split('\n');
        let line = beside(0, clean.next().unwrap_or(""), raw.next());
        Self { clean, raw, line }
    }

    /// The line `at` is on, which is never above the one asked for before.
    pub fn at(&mut self, at: usize) -> Line<'a> {
        while at > self.line.from + self.line.text.len() {
            let from = self.line.from + self.line.text.len() + 1;
            let Some(next) = self.clean.next() else { break };
            self.line = beside(from, next, self.raw.next());
        }
        self.line
    }
}

fn beside<'a>(from: usize, text: &'a str, raw: Option<&str>) -> Line<'a> {
    Line {
        from,
        text,
        as_written: raw.is_some_and(|raw| raw.trim_end() == text.trim_end()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_is_known_as_written_or_not() {
        let text = Text {
            raw: "one\nt\u{200B}wo\r\nthree \n",
            clean: "one\ntwo\r\nthree\n\nmore",
            lower: "",
            markup: false,
        };
        let mut lines = Lines::of(&text);
        for (at, from, line, as_written) in [
            (0, 0, "one", true),
            (3, 0, "one", true),
            (4, 4, "two\r", false),
            (9, 9, "three", true),
            (12, 9, "three", true),
            (15, 15, "", true),
            (18, 16, "more", false),
            (99, 16, "more", false),
        ] {
            let expected = Line {
                from,
                text: line,
                as_written,
            };
            assert_eq!(lines.at(at), expected, "{at}");
        }
    }
}
