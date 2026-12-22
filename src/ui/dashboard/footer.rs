//! How keys are set along the bottom: in one line of two groups where the
//! width allows, the second group under the first where it does not.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span, Text};

use super::skin::Look;

pub(super) type Pair<'a> = (&'a str, &'a str);

/// Before the first key of a line.
const EDGE: &str = " ";
/// Between two keys of a line.
pub(super) const BETWEEN: &str = "   ";
/// Between the two groups of a line, at the least.
const APART: usize = 3;

fn width_of(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// The first group at the left, the second at the right of its last line;
/// where they do not fit side by side, the second goes under the first. Its
/// last line is the fullest, as that one stays where there is little room.
pub(super) fn groups(
    left: &[Pair],
    right: &[Pair],
    width: usize,
    look: &Look,
) -> Vec<Line<'static>> {
    let mut lines = rows_of(caps(left, look), width);
    let from_the_end = caps(right, look).into_iter().rev().collect();
    let mut second = packed(from_the_end, width);
    second.reverse();
    second.iter_mut().for_each(|row| row.reverse());
    let mut second: Vec<Line> = second.into_iter().map(joined).collect();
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
    Text::from(rows_of(caps(pairs, look), width))
}

/// No more lines than there is room for. The last always stays: the way out
/// is there, and on the main screen the key of the page that has the rest.
pub(super) fn held_to(mut keys: Text<'static>, height: usize) -> Text<'static> {
    let over = keys.lines.len().saturating_sub(height);
    let last = keys.lines.len().saturating_sub(1);
    keys.lines.drain(last - over.min(last)..last);
    keys
}

/// The keys of a dialog, in one line of its text.
pub(super) fn hints(pairs: &[Pair], between: &'static str, look: &Look) -> Line<'static> {
    let (ornament, paint) = (look.skin.ornament, &look.paint);
    let mut line = Line::default();
    for (n, (key, what)) in pairs.iter().enumerate() {
        if n > 0 {
            line.push_span(between.fg(paint.label()));
        }
        line.extend(ornament.hint(key, what, paint));
    }
    line
}

/// A key with its word, as the skin draws it.
type Cap = Vec<Span<'static>>;

fn caps(pairs: &[Pair], look: &Look) -> Vec<Cap> {
    let (ornament, paint) = (look.skin.ornament, &look.paint);
    let caps = pairs
        .iter()
        .map(|(key, what)| ornament.cap(key, what, paint));
    caps.collect()
}

fn rows_of(caps: Vec<Cap>, width: usize) -> Vec<Line<'static>> {
    packed(caps, width).into_iter().map(joined).collect()
}

/// As many to a row as fit, in their order; at least one, and one row where
/// there are none.
fn packed(caps: Vec<Cap>, width: usize) -> Vec<Vec<Cap>> {
    let mut rows = vec![Vec::new()];
    let mut used = EDGE.len();
    for cap in caps {
        let wide = BETWEEN.len() + width_of(&cap);
        if let Some(row) = rows.last_mut()
            && (row.is_empty() || used + wide <= width)
        {
            used += wide - if row.is_empty() { BETWEEN.len() } else { 0 };
            row.push(cap);
        } else {
            used = EDGE.len() + wide - BETWEEN.len();
            rows.push(vec![cap]);
        }
    }
    rows
}

fn joined(row: Vec<Cap>) -> Line<'static> {
    let mut line = Line::raw(EDGE);
    for (n, cap) in row.into_iter().enumerate() {
        if n > 0 {
            line.push_span(BETWEEN);
        }
        line.extend(cap);
    }
    line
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

    #[test]
    fn the_second_group_is_fullest_at_its_end() {
        let look = Look::new(
            super::super::SKINS,
            super::super::SKINS[0],
            super::super::Depth::None,
        );
        let said = |left: &[Pair], right: &[Pair], width| -> Vec<String> {
            let lines = groups(left, right, width, &look);
            lines.iter().map(|line| line.to_string()).collect()
        };
        let (left, right) = (
            [("a", "open")],
            [("b", "one"), ("c", "two"), ("d", "three")],
        );
        let beside = said(&left, &right, 60);
        assert_eq!(beside.len(), 1);
        assert_eq!(beside[0].chars().count(), 59, "the last cell is free");
        let under = said(&left, &right, 32);
        assert_eq!(under.len(), 2, "{under:?}");
        assert!(
            under[1].ends_with("d three") && under[1].contains("b one"),
            "{under:?}"
        );
        let split = said(&left, &right, 20);
        assert_eq!(split.len(), 3, "{split:?}");
        assert!(
            split[1].trim() == "b one",
            "the odd one is first: {split:?}"
        );
        assert!(split[2].trim().starts_with("c two"), "{split:?}");
        assert!(split[2].ends_with("d three"), "{split:?}");
    }
}
