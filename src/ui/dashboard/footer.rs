//! How keys are set along the bottom: in one line of two groups where the
//! width allows, the second group under the first where it does not.

use ratatui::text::{Line, Span, Text};

use super::skin::Look;

pub(super) type Pair<'a> = (&'a str, &'a str);

/// Before the first key of a line.
const EDGE: &str = " ";
/// Between two keys of a line.
const BETWEEN: &str = "   ";
/// Between the two groups of a line, at the least.
const APART: usize = 3;

fn width_of(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// The first group at the left, the second at the right of its last line;
/// where they do not fit side by side, the second goes under the first.
pub(super) fn groups(
    left: &[Pair],
    right: &[Pair],
    width: usize,
    look: &Look,
) -> Vec<Line<'static>> {
    let mut lines = rows_of(left, width, look);
    let mut second = rows_of(right, width, look);
    let beside = match (lines.last(), second.as_slice()) {
        (Some(last), [only]) => last.width() + APART + only.width() < width,
        _ => false,
    };
    if beside && let Some(last) = lines.last_mut() {
        let only = second.remove(0);
        let gap = width - last.width() - only.width();
        last.push_span(Span::raw(" ".repeat(gap)));
        last.extend(only.spans.into_iter().skip(1));
        return lines;
    }
    for line in second {
        let gap = width.saturating_sub(line.width());
        let mut right_aligned = vec![Span::raw(" ".repeat(gap))];
        right_aligned.extend(line.spans.into_iter().skip(1));
        lines.push(Line::from(right_aligned));
    }
    lines
}

/// One group, going on under itself where the width ends.
pub(super) fn lay_out(pairs: &[Pair], width: usize, look: &Look) -> Text<'static> {
    Text::from(rows_of(pairs, width, look))
}

/// No more lines than there is room for. The last always stays: the way out
/// is there, and on the main screen the key of the page that has the rest.
pub(super) fn held_to(mut keys: Text<'static>, height: usize) -> Text<'static> {
    let over = keys.lines.len().saturating_sub(height);
    let last = keys.lines.len().saturating_sub(1);
    keys.lines.drain(last - over.min(last)..last);
    keys
}

fn rows_of(pairs: &[Pair], width: usize, look: &Look) -> Vec<Line<'static>> {
    let start = || Line::raw(EDGE);
    let mut lines = Vec::new();
    let mut line = start();
    let mut empty = true;
    for &(key, what) in pairs {
        let pair = look.skin.ornament.cap(key, what, &look.paint);
        let room = line.width() + BETWEEN.len() + width_of(&pair) <= width;
        if !empty && !room {
            lines.push(std::mem::replace(&mut line, start()));
            empty = true;
        }
        if !empty {
            line.push_span(BETWEEN);
        }
        line.extend(pair);
        empty = false;
    }
    lines.push(line);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_lines_do_not_fit_the_last_stays() {
        let held = |lines: usize, height| -> Vec<String> {
            let text = Text::from_iter((0..lines).map(|n| Line::raw(n.to_string())));
            let held = held_to(text, height);
            held.lines.iter().map(Line::to_string).collect()
        };
        assert_eq!(held(3, 4), ["0", "1", "2"]);
        assert_eq!(held(3, 3), ["0", "1", "2"]);
        assert_eq!(held(3, 2), ["0", "2"]);
        assert_eq!(held(3, 1), ["2"]);
        assert_eq!(held(3, 0), ["2"], "drawn into no row");
        assert_eq!(held(1, 1), ["0"]);
        assert!(held(0, 1).is_empty());
    }
}
