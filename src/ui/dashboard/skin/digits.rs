//! A share in digits three lines high, drawn with half blocks. Each is six
//! cells wide with one free after it, and ends half a line over the next text.

const LINES: usize = 3;
/// What has no number has a dash as wide as a digit.
const DASH: [&str; 5] = ["   ", "   ", "███", "   ", "   "];
/// Five half lines to a digit; the sixth is the air under it.
const DIGITS: [[&str; 5]; 10] = [
    ["███", "█ █", "█ █", "█ █", "███"],
    [" █ ", "██ ", " █ ", " █ ", "███"],
    ["███", "  █", "███", "█  ", "███"],
    ["███", "  █", "███", "  █", "███"],
    ["█ █", "█ █", "███", "  █", "  █"],
    ["███", "█  ", "███", "  █", "███"],
    ["███", "█  ", "███", "█ █", "███"],
    ["███", "  █", "  █", "  █", "  █"],
    ["███", "█ █", "███", "█ █", "███"],
    ["███", "█ █", "███", "  █", "███"],
];

/// Its lines, all of one width.
pub(super) fn large(share: Option<u8>) -> [String; LINES] {
    let shapes: Vec<_> = match share {
        None => vec![DASH],
        Some(share) => {
            let digits = share.to_string().into_bytes().into_iter();
            digits.map(|c| DIGITS[usize::from(c - b'0')]).collect()
        }
    };
    std::array::from_fn(|line| {
        let of_shape = |shape: &[&str; 5]| {
            let lower = shape.get(2 * line + 1).copied().unwrap_or("   ");
            halves(shape[2 * line], lower)
        };
        shapes.iter().map(of_shape).collect::<Vec<_>>().join(" ")
    })
}

/// Two half lines in one, every point of them two cells wide.
fn halves(upper: &str, lower: &str) -> String {
    let points = upper.chars().zip(lower.chars());
    let cells = points.flat_map(|point| {
        let cell = match (point.0 != ' ', point.1 != ' ') {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        };
        [cell; 2]
    });
    cells.collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_share_is_drawn_digit_by_digit() {
        assert_eq!(
            large(Some(39)),
            ["▀▀▀▀██ ██▀▀██", "▀▀▀▀██ ▀▀▀▀██", "▀▀▀▀▀▀ ▀▀▀▀▀▀"]
        );
        assert_eq!(large(Some(1)), ["▄▄██  ", "  ██  ", "▀▀▀▀▀▀"]);
        assert_eq!(large(None), ["      ", "▀▀▀▀▀▀", "      "]);
    }

    #[test]
    fn every_digit_is_another_and_all_are_of_one_width() {
        let drawn: BTreeSet<_> = (0..10).map(|n| large(Some(n))).collect();
        assert_eq!(drawn.len(), 10);
        for (share, width) in [(7, 6), (10, 13), (99, 13), (100, 20)] {
            let lines = large(Some(share));
            assert!(
                lines.iter().all(|line| line.chars().count() == width),
                "{share}"
            );
        }
    }
}
