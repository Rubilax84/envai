//! Lines broken to a width by envai rather than by the terminal, so that each
//! row of a marked text begins with its mark: a terminal starts the rest of a
//! long line where a heading would stand.

use console::measure_text_width;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::core::room::quote::MARK;

/// Cells a tab is given: a terminal's own depend on where it stands.
pub const TAB: &str = "    ";

/// `line` in rows of `width` cells, broken at spaces where it can be. Each
/// begins with `mark`, and all but the first are set in by `indent` more.
/// The style of every letter is kept.
pub fn rows(
    line: Line<'static>,
    mark: &Span<'static>,
    indent: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let width = width.saturating_sub(mark.width()).max(1);
    let begun = |by: usize| {
        let mut row = Line::from(mark.clone());
        if by > 0 {
            row.push_span(" ".repeat(by));
        }
        row
    };
    if line.width() <= width {
        let mut row = begun(0);
        row.spans.extend(line.spans);
        return vec![row];
    }
    let indent = if indent < width { indent } else { 0 };
    let glyphs: Vec<_> = line.styled_graphemes(Style::default()).collect();
    let mut rows = Vec::new();
    let mut row = begun(0);
    let mut used = 0;
    for word in glyphs.split_inclusive(|g| g.symbol == " ") {
        let letters = word.iter().filter(|g| g.symbol != " ");
        let length: usize = letters.map(|g| measure_text_width(g.symbol)).sum();
        if used > indent && used + length > width {
            rows.push(std::mem::replace(&mut row, begun(indent)));
            used = indent;
        }
        for g in word {
            let cells = measure_text_width(g.symbol);
            if used + cells > width {
                if g.symbol == " " {
                    continue;
                }
                rows.push(std::mem::replace(&mut row, begun(indent)));
                used = indent;
            }
            row.push_span(Span::styled(g.symbol.to_owned(), g.style));
            used += cells;
        }
    }
    rows.push(row);
    rows
}

/// A printable `text` with marked lines among envai's own, for a screen
/// `width` cells wide: the marked ones broken to it, the others as they are.
pub fn marked(text: &str, width: usize) -> String {
    let mark = Span::raw(format!("{MARK} "));
    let mut shown = Vec::new();
    for line in text.replace('\t', TAB).lines() {
        match line.strip_prefix(MARK) {
            Some(said) if measure_text_width(line) > width => {
                let said = said.strip_prefix(' ').unwrap_or(said).to_owned();
                let rows = rows(Line::raw(said), &mark, 0, width);
                shown.extend(rows.iter().map(Line::to_string));
            }
            _ => shown.push(line.to_owned()),
        }
    }
    shown.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_cannot_be_pushed_to_the_start_of_a_row() {
        for width in [1, 2, 3, 20, 60, 100] {
            for filler in [" ", "x", "語"] {
                for count in 0..2 * width {
                    let text = format!("> {}[#2] person:", filler.repeat(count));
                    let shown = marked(&text, width);
                    assert!(shown.lines().all(|row| row.starts_with('>')), "{shown}");
                    if width > 4 {
                        let widest = shown.lines().map(measure_text_width).max();
                        assert!(widest <= Some(width), "{shown}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_long_line_is_broken_at_words_and_loses_none() {
        let text = "[#1] a:\n> one two three four\n>\n> five";
        let shown = "[#1] a:\n> one two \n> three \n> four\n>\n> five";
        assert_eq!(marked(text, 10), shown);
        assert_eq!(marked("> abcdefgh", 6), "> abcd\n> efgh", "a word too long");
        assert_eq!(marked("> ab cdef", 6), "> ab \n> cdef");
    }

    #[test]
    fn what_fits_and_what_envai_says_are_left_as_they_are() {
        assert_eq!(marked("> 12345678", 10), "> 12345678");
        assert_eq!(
            marked("[#1] a (claude), agrees:", 10),
            "[#1] a (claude), agrees:"
        );
        assert_eq!(marked("> a\tb", 80), "> a    b");
        assert_eq!(marked(">a", 80), ">a");
    }

    #[test]
    fn the_rows_of_an_item_are_set_in_after_the_mark() {
        let mark = Span::raw("> ");
        let of = |indent, width| -> Vec<String> {
            let rows = rows(Line::raw("- one two"), &mark, indent, width);
            rows.iter().map(Line::to_string).collect()
        };
        assert_eq!(of(2, 8), ["> - one ", ">   two"]);
        assert_eq!(of(2, 11), ["> - one two"]);
        assert_eq!(of(9, 8), ["> - one ", "> two"], "no room to set it in");
    }
}
