//! How keys are set along the bottom: in one line of two groups where the
//! width allows, the second group under the first where it does not, and
//! rows of their own beneath, wrapped at the width.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span, Text};

use super::paint::Paint;
use super::tones::Role;

pub(super) type Pair<'a> = (&'a str, &'a str);

/// Between two keys of a line.
const BETWEEN: &str = "   ";
/// Between the two groups of a line, at the least.
const APART: usize = 3;
/// Where a row was cut short.
const MORE: &str = " …";
/// Between a row's name and its keys.
const AFTER_NAME: usize = 2;

/// Keys that work on one thing, with its name before them.
pub(super) struct Row<'a> {
    pub name: Span<'static>,
    pub pairs: Vec<Pair<'a>>,
}

/// A key and what it does.
pub(super) fn key((key, what): Pair, paint: &Paint) -> [Span<'static>; 2] {
    [
        key.to_owned().fg(paint.role(Role::Bright)).bold(),
        format!(" {what}").fg(paint.label()),
    ]
}

fn width_of(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// The first group at the left, the second at the right of its last line;
/// where they do not fit side by side, the second goes under the first.
pub(super) fn groups(
    left: &[Pair],
    right: &[Pair],
    width: usize,
    paint: &Paint,
) -> Vec<Line<'static>> {
    let first = Row {
        name: Span::default(),
        pairs: left.to_vec(),
    };
    let mut lines = rows_of(&[first], width, None, paint);
    let second = Row {
        name: Span::default(),
        pairs: right.to_vec(),
    };
    let mut second = rows_of(&[second], width, None, paint);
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

/// Every row starts a line, its keys after the names, and goes on under its
/// own keys where the width ends.
pub(super) fn lay_out(rows: &[Row], width: usize, paint: &Paint) -> Text<'static> {
    Text::from(rows_of(rows, width, None, paint))
}

/// At most `most` lines of each row, the last ending in `…` where keys were
/// left out.
pub(super) fn rows_of(
    rows: &[Row],
    width: usize,
    most: Option<usize>,
    paint: &Paint,
) -> Vec<Line<'static>> {
    let widest = rows.iter().map(|row| row.name.width()).max().unwrap_or(0);
    let indent = match widest {
        0 => 1,
        widest => 1 + widest + AFTER_NAME,
    };
    let mut lines = Vec::new();
    for row in rows {
        let pad = indent - 1 - row.name.width();
        let mut line = Line::from(vec![
            Span::raw(" "),
            row.name.clone(),
            " ".repeat(pad).into(),
        ]);
        let mut empty = true;
        let mut made = 1;
        for &pair in &row.pairs {
            let pair = key(pair, paint);
            let room = line.width() + BETWEEN.len() + width_of(&pair) <= width;
            if !empty && !room {
                if most.is_some_and(|most| made >= most) {
                    line.push_span(Span::raw(MORE).fg(paint.label()));
                    break;
                }
                lines.push(std::mem::replace(&mut line, Line::raw(" ".repeat(indent))));
                made += 1;
                empty = true;
            }
            if !empty {
                line.push_span(BETWEEN);
            }
            line.extend(pair);
            empty = false;
        }
        lines.push(line);
    }
    lines
}
